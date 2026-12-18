//! A join by a dedicated server's operator npub (`axenstax://<npub>`), off the frame (2026-12 security
//! review C7). Native only.
//!
//! The relay lookup runs on one worker thread with its own one-thread runtime, kept for later lookups, and
//! answers on a channel the game polls once a frame ([`crate::GameState::poll_npub_join`]). It is bounded
//! by [`crate::server_resolve_native::RESOLVE_CAP`] inside, and by [`ATTEMPT_CAP`] here in case the worker
//! never answers. While it runs the lobby shows a "Connecting…" window naming the operator by a short npub
//! (never a name another party chose), with Cancel (Escape and a controller's Back close it too).
//!
//! One join at a time, across every way in: a press while another join (Fray, contact, invite, a seat or a
//! world about to be entered) is under way is refused, and an answer that arrives while one has appeared
//! is refused too, so this path never replaces another's client.
//!
//! One attempt at a time: a new one replaces the old. Letting an attempt go drops its receiver, so a late
//! answer from a cancelled or replaced lookup has nowhere to land and can never start a join, and sets its
//! cancel flag, which the worker checks every [`CANCEL_CHECK`]: the lookup is dropped with its relay
//! sockets and the worker moves on to the next attempt. (A DNS lookup tokio has handed to its blocking pool
//! runs to the end on that pool; nothing waits for it.) The window is tied to its attempt by id: once the
//! window is gone (Cancel, Escape, Back, the lobby left for a world) the attempt is let go unread.
//!
//! The poll that can act on an answer runs only in a lobby frame that has handled its input: after the
//! menu's egui pass (the Cancel click), the controller's Back (`pad::lobby_nav`) and the lobby's actions,
//! never at the top of the frame, where the lobby's 50 ms frame cap can return before any input is read
//! (independent re-review, blocker 1). Escape is handled as its key event arrives. Outside the lobby the
//! attempt is let go at the top of the frame, unread ([`NpubJoins::let_go`]). An answer is also never acted
//! on at the poll that reads it: it is held, and acted on at the next poll only if the window is still
//! showing that attempt, so a whole frame's input comes between and a Cancel pressed the frame an answer
//! arrives always wins (independent review, blocker 1).
//!
//! Everything after the lookup is the path the blocking join took, in the same order:
//! [`super::join_resolved_server`] (the first endpoint, then the join's arm asked again, review fix D-R16,
//! then the dial), [`super::connect_websocket_native`] (the sign-in generation, D-R13, D-R18), the visit's
//! arm recorded on the client (D-R3, D-R13), My Servers written only on the verified `JoinAccept`.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use web_time::{Duration, Instant};

use crate::GameMode;
use crate::menu::MenuDialog;
use crate::server_resolve::ResolvedServer;

/// The Connecting window's title.
pub(crate) const TITLE: &str = "Connecting…";
/// The Connecting window's second line.
pub(crate) const MAY_TAKE: &str = "This can take a few seconds.";
/// The Connecting window's button.
pub(crate) const CANCEL: &str = "Cancel";
/// Why an attempt whose worker never answered in time ended (after `join_failure_notice`'s "Couldn't join
/// <address>:").
pub(crate) const NOT_FOUND_IN_TIME: &str = "the server couldn't be found in time.";
/// Why an attempt whose worker stopped without an answer ended.
const LOOKUP_STOPPED: &str = "the search for the server stopped.";
/// Why a join by npub was not started, or not finished: another join is under way.
pub(crate) const ANOTHER_JOIN: &str = "something else is still connecting. Try again once it has finished.";
/// The lobby's line when a room code, LAN room or Keep join was not started: another join is under way.
pub(crate) const ANOTHER_JOIN_LINE: &str = "Something else is still connecting. Try again once it has finished.";

/// The Connecting window's first line.
pub(crate) fn looking_for(name: &str) -> String {
    format!("Looking for {name}'s server…")
}

/// The longest an attempt waits for its lookup: the lookup's own cap, and a little for its worker to start
/// and answer. The worker gives up at `RESOLVE_CAP`; this ends an attempt whose worker never says so. An
/// answer read at or after it is not taken.
pub(crate) const ATTEMPT_CAP: Duration =
    Duration::from_secs(crate::server_resolve_native::RESOLVE_CAP.as_secs() + 2);

/// How often the worker looks at a lookup's cancel flag.
const CANCEL_CHECK: Duration = Duration::from_millis(50);

/// What an attempt was started with, handed back when its lookup answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ctx {
    /// The operator the address pins.
    pub operator_npub: String,
    /// What the player asked to join, for the failure line.
    pub address: String,
    /// The join's arm, checked at the press.
    pub arm: crate::join_rules::Arm,
    /// The sign-in generation the arm was checked under.
    pub checked: u64,
}

/// Sets the attempt's cancel flag when the attempt is let go, however that happens.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// One lookup under way.
struct Attempt<R> {
    id: u64,
    started: Instant,
    rx: mpsc::Receiver<Result<R, String>>,
    ctx: Ctx,
    /// The answer read at the last poll, acted on at the next if the window still shows this attempt.
    held: Option<Result<R, String>>,
    _cancel: CancelOnDrop,
}

/// What a poll found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Poll<R> {
    /// No attempt.
    Idle,
    /// The attempt is still looking, or its answer is held for the next poll.
    Waiting,
    /// The attempt's window was closed (or replaced): the attempt was let go unread.
    LetGo,
    /// The lookup answered (or ran out of time) a poll ago and the window still shows it: the attempt is over.
    Done(Ctx, Result<R, String>),
}

/// A job for the lookup worker, run on its runtime.
type Job = Box<dyn FnOnce(&tokio::runtime::Runtime) + Send>;

/// The lobby's one join by npub, and the one worker its lookups run on.
pub(crate) struct NpubJoins<R = ResolvedServer> {
    current: Option<Attempt<R>>,
    next_id: u64,
    worker: Option<mpsc::Sender<Job>>,
}

impl<R> Default for NpubJoins<R> {
    fn default() -> Self {
        Self { current: None, next_id: 0, worker: None }
    }
}

/// Hand `job` to the lookup worker, starting it if there is none (or it has stopped). The worker runs one
/// job at a time, so at most one lookup is live; a job queued behind a cancelled one waits at most
/// [`CANCEL_CHECK`] for it. Returns false if no worker could be started (the job, and its sender, dropped).
fn submit(worker: &mut Option<mpsc::Sender<Job>>, job: Job) -> bool {
    let job = match worker.as_ref() {
        Some(tx) => match tx.send(job) {
            Ok(()) => return true,
            Err(mpsc::SendError(job)) => job,
        },
        None => job,
    };
    let (tx, rx) = mpsc::channel::<Job>();
    let spawned = std::thread::Builder::new().name("npub-join".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                log::error!("[join] could not start the server search's runtime: {e}");
                return;
            }
        };
        while let Ok(job) = rx.recv() {
            job(&rt);
        }
        // Nothing waits for a DNS lookup still on the blocking pool.
        rt.shutdown_background();
    });
    if let Err(e) = spawned {
        log::error!("[join] could not start the server search: {e}");
        *worker = None;
        return false;
    }
    let sent = tx.send(job).is_ok();
    *worker = Some(tx);
    sent
}

/// Resolves once `flag` is set.
async fn cancelled(flag: &AtomicBool) {
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(CANCEL_CHECK).await;
    }
}

impl<R: Send + 'static> NpubJoins<R> {
    /// Start an attempt, letting go of any attempt still under way. `spawn` is handed the sender the lookup
    /// answers on and the attempt's cancel flag; it must not block. Returns the attempt's id, which the
    /// Connecting window carries.
    pub(crate) fn start_with(
        &mut self,
        ctx: Ctx,
        now: Instant,
        spawn: impl FnOnce(mpsc::Sender<Result<R, String>>, Arc<AtomicBool>),
    ) -> u64 {
        // Let go of the old one first: its receiver is dropped and its flag set, so its late answer goes
        // nowhere and its lookup stops.
        self.current = None;
        self.next_id += 1;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        spawn(tx, cancel.clone());
        self.current =
            Some(Attempt { id: self.next_id, started: now, rx, ctx, held: None, _cancel: CancelOnDrop(cancel) });
        self.next_id
    }

    /// Start an attempt whose lookup (the future `lookup` makes) runs on the worker, until it answers or the
    /// attempt is let go.
    pub(crate) fn start<F>(&mut self, ctx: Ctx, now: Instant, lookup: impl FnOnce() -> F + Send + 'static) -> u64
    where
        F: Future<Output = Result<R, String>>,
    {
        let mut worker = self.worker.take();
        let id = self.start_with(ctx, now, |tx, cancel| {
            let job: Job = Box::new(move |rt| {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let answer = rt.block_on(async move {
                    tokio::select! {
                        answer = lookup() => Some(answer),
                        () = cancelled(&cancel) => None,
                    }
                });
                // Nobody listening (cancelled or replaced) is fine: the answer is dropped.
                if let Some(answer) = answer {
                    let _ = tx.send(answer);
                }
            });
            // With no worker the sender went with the job: the poll says the search stopped.
            submit(&mut worker, job);
        });
        self.worker = worker;
        id
    }

    /// The attempt under way, if any.
    pub(crate) fn current(&self) -> Option<u64> {
        self.current.as_ref().map(|a| a.id)
    }

    /// Let the attempt go unread (the player left the lobby): its receiver is dropped and its worker told to
    /// stop. Returns whether there was one.
    pub(crate) fn let_go(&mut self) -> bool {
        self.current.take().is_some()
    }

    /// Poll the attempt, once a frame. `shown` is the attempt the lobby's Connecting window is for (`None`
    /// with no such window): an attempt whose window is gone is let go unread. An answer is read at one poll
    /// and handed back at the next, so the frame's input comes between. A finished attempt is over.
    pub(crate) fn poll(&mut self, shown: Option<u64>, now: Instant) -> Poll<R> {
        let Some(attempt) = self.current.as_mut() else {
            return Poll::Idle;
        };
        if shown != Some(attempt.id) {
            self.current = None;
            return Poll::LetGo;
        }
        if attempt.held.is_some() {
            let attempt = self.current.take().expect("checked above");
            return Poll::Done(attempt.ctx, attempt.held.expect("checked above"));
        }
        // The deadline first: an answer read at or after it is not taken (independent review, 3).
        let answer = if now.saturating_duration_since(attempt.started) >= ATTEMPT_CAP {
            Err(NOT_FOUND_IN_TIME.to_string())
        } else {
            match attempt.rx.try_recv() {
                Ok(answer) => answer,
                Err(mpsc::TryRecvError::Disconnected) => Err(LOOKUP_STOPPED.to_string()),
                Err(mpsc::TryRecvError::Empty) => return Poll::Waiting,
            }
        };
        attempt.held = Some(answer);
        Poll::Waiting
    }
}

/// Whether a join is under way: a Fray join, an online join or preparation, a seat, a world waiting to be
/// entered, or a join by npub looking for its server (`npub_pending`, [`NpubJoins::current`]). Every press
/// that starts a join asks it first (npub, address, room code, LAN room, Keep), so one join runs at a time
/// (independent re-review, blocker 2). Generic so the menu arm (which holds the menu) can pass the fields
/// themselves.
pub(crate) fn others_pending<A, B, C, D, E>(
    fray_join: &Option<A>,
    online_join: &Option<B>,
    online_prep: &Option<C>,
    remote_client: &Option<D>,
    pending_online_world: &Option<E>,
    npub_pending: bool,
) -> bool {
    fray_join.is_some()
        || online_join.is_some()
        || online_prep.is_some()
        || remote_client.is_some()
        || pending_online_world.is_some()
        || npub_pending
}

/// What the Connecting window calls the operator: a short npub. Never a book name: a name in the book can
/// have come from a host (an invite's world name kept as a contact's name), and nothing in the row says
/// which (independent review, 5).
fn operator_label(operator_npub: &str) -> String {
    crate::display_text::sanitise(&crate::friends_ui::short_npub(operator_npub), 48, 192)
}

/// The press: unless another join is under way (`others`), start the lookup for `ctx` on the player's
/// relays and return the Connecting window for it.
pub(crate) fn begin(joins: &mut NpubJoins, ctx: Ctx, relays: &[String], others: bool) -> Result<MenuDialog, &'static str> {
    if others {
        return Err(ANOTHER_JOIN);
    }
    let name = operator_label(&ctx.operator_npub);
    let npub = ctx.operator_npub.clone();
    let relays = relays.to_vec();
    log::info!("[join] looking for {npub}'s server on {} relays", relays.len());
    let attempt = joins.start(ctx, Instant::now(), move || async move {
        crate::server_resolve_native::resolve_by_npub(&npub, &relays).await
    });
    Ok(MenuDialog::Connecting { attempt, name })
}

impl crate::GameState {
    /// Outside the lobby, at the top of every frame: the attempt belongs to the lobby's Connecting window, so
    /// it is let go unread (nothing is ever acted on here).
    pub(crate) fn let_go_of_npub_join_outside_lobby(&mut self) {
        if !matches!(self.mode, GameMode::Menu(_)) && self.npub_join.let_go() {
            log::info!("[join] the lobby was left, so the server search was let go");
        }
    }

    /// The join by npub under way, never blocking. Called only in a lobby frame after its input has been
    /// handled (the menu's egui pass, the controller's Back, the lobby's actions), never from a frame the
    /// lobby's frame cap cut short. Let go when its window is gone; once its answer has been held over a
    /// frame with the window still up, the window closes and the join goes on as a press did, or the lobby
    /// says why not.
    pub(crate) fn poll_npub_join(&mut self) {
        let shown = match &self.mode {
            GameMode::Menu(menu) => match &menu.dialog {
                MenuDialog::Connecting { attempt, .. } => Some(*attempt),
                _ => None,
            },
            _ => None,
        };
        let (ctx, answer) = match self.npub_join.poll(shown, Instant::now()) {
            Poll::Idle | Poll::Waiting => return,
            Poll::LetGo => {
                log::info!("[join] the server search was cancelled");
                return;
            }
            Poll::Done(ctx, answer) => (ctx, answer),
        };
        if let GameMode::Menu(ref mut menu) = self.mode {
            menu.dialog = MenuDialog::None;
        }
        let Ctx { operator_npub, address, arm, checked } = ctx;
        // One join at a time: another that appeared meanwhile keeps its place, and nothing is dialled.
        let answer = match others_pending(
            &self.fray_join,
            &self.online_join,
            &self.online_prep,
            &self.remote_client,
            &self.pending_online_world,
            self.npub_join.current().is_some(),
        ) {
            true => Err(ANOTHER_JOIN.to_string()),
            false => answer,
        };
        let joined = super::join_resolved_server(
            &operator_npub,
            move || answer,
            || match crate::join_rules::visit_refused(Some(arm), checked, false, &crate::join_rules::Here::now()) {
                Some(why) => Err(why.to_string()),
                None => Ok(()),
            },
            |endpoint, operator| super::connect_websocket_native(endpoint, operator, checked),
        );
        match joined {
            Ok((mut client, pending)) => {
                log::info!("Connected to {address}, joining game...");
                client.my_server_on_verify = Some(pending);
                // The world keeps the way in it was let in by (review fix D-R3), and the sign-in it was
                // checked under (D-R13).
                client.set_visit(arm, checked);
                self.transit = None; // Tier 3 S12a (D8): an unrelated visit ends the way home.
                self.fresh_connection_rope_state();
                self.remote_client = Some(client);
                if let GameMode::Menu(ref mut menu) = self.mode {
                    menu.notice = None;
                }
                // Entered as a join on the lobby's next frame; terrain is regenerated from the seed in
                // JoinAccept.
                self.pending_online_world = Some("remote_game".to_string());
            }
            Err(e) => {
                log::error!("Failed to connect: {e}");
                if let GameMode::Menu(ref mut menu) = self.mode {
                    menu.notice = Some(crate::lan_host::join_failure_notice(&address, &e));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(address: &str) -> Ctx {
        Ctx {
            operator_npub: "npub1operator".to_string(),
            address: address.to_string(),
            arm: crate::join_rules::Arm::UnpinnedAddress,
            checked: 7,
        }
    }

    /// Start an attempt whose sender and cancel flag the test holds.
    fn start(
        joins: &mut NpubJoins<u32>,
        address: &str,
        now: Instant,
    ) -> (u64, mpsc::Sender<Result<u32, String>>, Arc<AtomicBool>) {
        let mut held = None;
        let id = joins.start_with(ctx(address), now, |tx, cancel| held = Some((tx, cancel)));
        let (tx, cancel) = held.expect("the spawn was handed the sender");
        (id, tx, cancel)
    }

    /// Poll the shown attempt until it is done (the real worker answers on its own time).
    fn poll_until_done(joins: &mut NpubJoins<u32>, id: u64) -> Poll<u32> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match joins.poll(Some(id), Instant::now()) {
                Poll::Waiting if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
                other => return other,
            }
        }
    }

    #[test]
    fn an_answer_is_held_a_frame_then_ends_the_attempt_with_its_context() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, _) = start(&mut joins, "axenstax://a", now);
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        tx.send(Ok(42)).unwrap();
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting, "read, and held over the frame's input");
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Ok(42)));
        assert_eq!(joins.current(), None, "a finished attempt is over");
        assert_eq!(joins.poll(Some(id), now), Poll::Idle);
    }

    /// Independent review, blocker 1: the answer arrives the frame Cancel (or a controller's Back) is
    /// pressed. The frame's input closes the window before the answer is acted on, so no join starts.
    #[test]
    fn an_answer_and_a_cancel_in_the_same_frame_start_no_join() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, cancel) = start(&mut joins, "axenstax://a", now);
        tx.send(Ok(1)).unwrap();
        // The frame's poll (before input) reads the answer...
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        // ...then the frame's input closes the window, and the next poll lets the attempt go.
        assert_eq!(joins.poll(None, now), Poll::LetGo);
        assert!(cancel.load(Ordering::Relaxed), "its worker is told to stop");
        assert_eq!(joins.poll(None, now), Poll::Idle, "nothing comes of it");
    }

    /// One lobby frame in the order `update_and_render_frame` runs it: a frame the lobby's 50 ms cap cuts
    /// short returns before the input and the poll (`None`); a full frame handles its input first
    /// (`cancel` closes the window, as a Cancel click, a controller's Back or Escape does) and polls after.
    fn lobby_frame(
        joins: &mut NpubJoins<u32>,
        shown: &mut Option<u64>,
        capped: bool,
        cancel: bool,
        now: Instant,
    ) -> Option<Poll<u32>> {
        if capped {
            return None;
        }
        if cancel {
            *shown = None;
        }
        Some(joins.poll(*shown, now))
    }

    /// Independent re-review, blocker 1: an answer read at one full frame is never acted on in a frame the
    /// lobby's cap cut short (it handled no input), and the next full frame's Cancel still wins.
    #[test]
    fn a_frame_cut_short_by_the_lobby_cap_never_acts_on_an_answer() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, cancel) = start(&mut joins, "axenstax://a", now);
        let mut shown = Some(id);
        tx.send(Ok(1)).unwrap();
        assert_eq!(lobby_frame(&mut joins, &mut shown, false, false, now), Some(Poll::Waiting), "read and held");
        for _ in 0..3 {
            assert_eq!(lobby_frame(&mut joins, &mut shown, true, false, now), None, "a capped frame does nothing");
        }
        assert_eq!(joins.current(), Some(id), "still held through the capped frames");
        assert_eq!(lobby_frame(&mut joins, &mut shown, false, true, now), Some(Poll::LetGo), "the Cancel wins");
        assert!(cancel.load(Ordering::Relaxed));
        assert_eq!(lobby_frame(&mut joins, &mut shown, false, false, now), Some(Poll::Idle), "no join starts");

        // With no Cancel, the answer is acted on only at a full frame after the one that read it.
        let (id, tx, _) = start(&mut joins, "axenstax://b", now);
        let mut shown = Some(id);
        tx.send(Ok(2)).unwrap();
        assert_eq!(lobby_frame(&mut joins, &mut shown, false, false, now), Some(Poll::Waiting));
        assert_eq!(lobby_frame(&mut joins, &mut shown, true, false, now), None);
        assert_eq!(
            lobby_frame(&mut joins, &mut shown, false, false, now),
            Some(Poll::Done(ctx("axenstax://b"), Ok(2)))
        );
    }

    /// Outside the lobby the attempt is let go unread, and its late answer has nowhere to land.
    #[test]
    fn letting_go_drops_the_attempt_unread() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        assert!(!joins.let_go(), "nothing to let go");
        let (id, tx, cancel) = start(&mut joins, "axenstax://a", now);
        assert!(joins.let_go());
        assert!(cancel.load(Ordering::Relaxed), "its worker is told to stop");
        assert!(tx.send(Ok(1)).is_err(), "nobody is listening");
        assert_eq!(joins.poll(Some(id), now), Poll::Idle);
    }

    #[test]
    fn a_failed_lookup_ends_the_attempt_with_its_reason() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, _) = start(&mut joins, "axenstax://a", now);
        tx.send(Err("no relay answered".into())).unwrap();
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Err("no relay answered".into())));
    }

    #[test]
    fn a_closed_window_lets_the_attempt_go_and_its_late_answer_is_dropped() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (_id, tx, cancel) = start(&mut joins, "axenstax://a", now);
        // Cancel, Escape or Back: the lobby has no Connecting window any more.
        assert_eq!(joins.poll(None, now), Poll::LetGo);
        assert!(cancel.load(Ordering::Relaxed), "its worker is told to stop");
        assert!(tx.send(Ok(1)).is_err(), "nobody is listening for the late answer");
        assert_eq!(joins.poll(None, now), Poll::Idle, "nothing comes of it");
    }

    #[test]
    fn a_window_for_another_attempt_lets_this_one_go() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, _) = start(&mut joins, "axenstax://a", now);
        tx.send(Ok(1)).unwrap();
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        // Even with its answer held, an attempt whose window is not shown never finishes.
        assert_eq!(joins.poll(Some(id + 1), now), Poll::LetGo);
        assert_eq!(joins.poll(Some(id), now), Poll::Idle);
    }

    #[test]
    fn a_lookup_that_never_answers_runs_out_of_time() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, _tx, _) = start(&mut joins, "axenstax://a", now);
        assert_eq!(joins.poll(Some(id), now + ATTEMPT_CAP - Duration::from_millis(1)), Poll::Waiting);
        assert_eq!(joins.poll(Some(id), now + ATTEMPT_CAP), Poll::Waiting);
        assert_eq!(
            joins.poll(Some(id), now + ATTEMPT_CAP),
            Poll::Done(ctx("axenstax://a"), Err(NOT_FOUND_IN_TIME.to_string()))
        );
        assert!(ATTEMPT_CAP > crate::server_resolve_native::RESOLVE_CAP, "the lookup's own cap answers first");
    }

    /// Independent review, 3: an answer that is waiting when the deadline is passed is not taken.
    #[test]
    fn an_answer_read_after_the_deadline_is_not_taken() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, _) = start(&mut joins, "axenstax://a", now);
        tx.send(Ok(9)).unwrap();
        assert_eq!(joins.poll(Some(id), now + ATTEMPT_CAP), Poll::Waiting);
        assert_eq!(
            joins.poll(Some(id), now + ATTEMPT_CAP),
            Poll::Done(ctx("axenstax://a"), Err(NOT_FOUND_IN_TIME.to_string()))
        );
    }

    #[test]
    fn a_worker_that_stops_without_an_answer_ends_the_attempt() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx, _) = start(&mut joins, "axenstax://a", now);
        drop(tx);
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Err(LOOKUP_STOPPED.to_string())));
    }

    #[test]
    fn a_second_attempt_replaces_the_first() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (first, tx_first, cancel_first) = start(&mut joins, "axenstax://a", now);
        let (second, tx_second, _) = start(&mut joins, "axenstax://b", now);
        assert_ne!(first, second);
        assert_eq!(joins.current(), Some(second), "one attempt at a time");
        assert!(cancel_first.load(Ordering::Relaxed), "the first attempt's worker is told to stop");
        assert!(tx_first.send(Ok(1)).is_err(), "the first attempt's answer goes nowhere");
        assert_eq!(joins.poll(Some(second), now), Poll::Waiting);
        tx_second.send(Ok(2)).unwrap();
        assert_eq!(joins.poll(Some(second), now), Poll::Waiting);
        assert_eq!(joins.poll(Some(second), now), Poll::Done(ctx("axenstax://b"), Ok(2)));
    }

    #[test]
    fn a_real_worker_answers_through_the_poll() {
        let mut joins = NpubJoins::<u32>::default();
        let id = joins.start(ctx("axenstax://a"), Instant::now(), || async { Ok(5) });
        assert_eq!(poll_until_done(&mut joins, id), Poll::Done(ctx("axenstax://a"), Ok(5)));
    }

    /// Independent review, 4: a replaced lookup that would never finish is stopped, and the one worker goes on
    /// to the next attempt (jobs run one at a time on it, so the second answers only once the first stopped).
    #[test]
    fn a_replaced_lookup_stops_and_the_one_worker_answers_the_next() {
        let mut joins = NpubJoins::<u32>::default();
        let _stuck = joins.start(ctx("axenstax://a"), Instant::now(), || std::future::pending::<Result<u32, String>>());
        // Give the worker time to be inside the stuck lookup.
        std::thread::sleep(Duration::from_millis(100));
        let id = joins.start(ctx("axenstax://b"), Instant::now(), || async { Ok(7) });
        assert_eq!(poll_until_done(&mut joins, id), Poll::Done(ctx("axenstax://b"), Ok(7)));
    }

    /// Independent review, blocker 2: one join at a time across every way in.
    #[test]
    fn a_press_while_another_join_is_under_way_starts_nothing() {
        let none: Option<()> = None;
        let some = Some(());
        assert!(!others_pending(&none, &none, &none, &none, &none, false));
        for k in 0..5 {
            let pick = |i: usize| if i == k { &some } else { &none };
            assert!(others_pending(pick(0), pick(1), pick(2), pick(3), pick(4), false), "field {k}");
        }
        assert!(others_pending(&none, &none, &none, &none, &none, true), "a join by npub looking for its server");
        let mut joins = NpubJoins::default();
        assert_eq!(begin(&mut joins, ctx("axenstax://a"), &[], true).err(), Some(ANOTHER_JOIN));
        assert_eq!(joins.current(), None, "no attempt started");
        assert!(joins.worker.is_none(), "no worker started");
    }

    #[test]
    fn the_window_names_the_operator_by_a_short_npub_and_the_words_are_plain() {
        let npub = "npub1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq";
        assert_eq!(operator_label(npub), crate::friends_ui::short_npub(npub));
        assert_eq!(looking_for("npub1abc"), "Looking for npub1abc's server…");
        assert_eq!(
            crate::lan_host::join_failure_notice("axenstax://npub1x", NOT_FOUND_IN_TIME),
            "Couldn't join axenstax://npub1x: the server couldn't be found in time."
        );
    }
}
