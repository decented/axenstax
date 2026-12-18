//! A join by a dedicated server's operator npub (`axenstax://<npub>`), off the frame (2026-12 security
//! review C7). Native only.
//!
//! The relay lookup runs on a worker thread with its own one-thread runtime and answers on a channel the
//! game polls once a frame ([`crate::GameState::poll_npub_join`]); it is bounded by
//! [`crate::server_resolve_native::RESOLVE_CAP`] inside, and by [`ATTEMPT_CAP`] here in case the worker
//! never answers. While it runs the lobby shows a "Connecting…" window naming the operator as the player's
//! own book names them, with Cancel (Escape and a controller's Back close it too).
//!
//! One attempt at a time: a new one replaces the old. An attempt is let go by dropping it, which drops its
//! receiver, so a late answer from a cancelled or replaced lookup has nowhere to land and can never start a
//! join. The window is tied to its attempt by id: once the window is gone (Cancel, Escape, Back, the lobby
//! left for a world) the attempt is let go unread.
//!
//! Everything after the lookup is the path the blocking join took, in the same order:
//! [`super::join_resolved_server`] (the first endpoint, then the join's arm asked again, review fix D-R16,
//! then the dial), [`super::connect_websocket_native`] (the sign-in generation, D-R13, D-R18), the visit's
//! arm recorded on the client (D-R3, D-R13), My Servers written only on the verified `JoinAccept`.

use std::sync::mpsc;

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
/// Why an attempt whose worker never answered ended (after `join_failure_notice`'s "Couldn't join <address>:").
pub(crate) const NOT_FOUND_IN_TIME: &str = "the server couldn't be found in time.";
/// Why an attempt whose worker stopped without an answer ended.
const LOOKUP_STOPPED: &str = "the search for the server stopped.";

/// The Connecting window's first line.
pub(crate) fn looking_for(name: &str) -> String {
    format!("Looking for {name}'s server…")
}

/// The longest an attempt waits for its lookup: the lookup's own cap, and a little for its worker to start
/// and answer. The worker gives up at `RESOLVE_CAP`; this ends an attempt whose worker never says so.
pub(crate) const ATTEMPT_CAP: Duration =
    Duration::from_secs(crate::server_resolve_native::RESOLVE_CAP.as_secs() + 2);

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

/// One lookup under way.
struct Attempt<R> {
    id: u64,
    started: Instant,
    rx: mpsc::Receiver<Result<R, String>>,
    ctx: Ctx,
}

/// What a poll found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Poll<R> {
    /// No attempt.
    Idle,
    /// The attempt is still looking.
    Waiting,
    /// The attempt's window was closed (or replaced): the attempt was let go unread.
    LetGo,
    /// The lookup answered (or ran out of time); the attempt is over.
    Done(Ctx, Result<R, String>),
}

/// The lobby's one join by npub.
pub(crate) struct NpubJoins<R = ResolvedServer> {
    current: Option<Attempt<R>>,
    next_id: u64,
}

impl<R> Default for NpubJoins<R> {
    fn default() -> Self {
        Self { current: None, next_id: 0 }
    }
}

impl<R: Send + 'static> NpubJoins<R> {
    /// Start an attempt, letting go of any attempt still under way. `spawn` is handed the sender the lookup
    /// answers on; it must not block. Returns the attempt's id, which the Connecting window carries.
    pub(crate) fn start_with(&mut self, ctx: Ctx, now: Instant, spawn: impl FnOnce(mpsc::Sender<Result<R, String>>)) -> u64 {
        // Let go of the old one first: its receiver is dropped, so its late answer goes nowhere.
        self.current = None;
        self.next_id += 1;
        let (tx, rx) = mpsc::channel();
        spawn(tx);
        self.current = Some(Attempt { id: self.next_id, started: now, rx, ctx });
        self.next_id
    }

    /// Start an attempt whose `lookup` runs on its own worker thread.
    pub(crate) fn start(&mut self, ctx: Ctx, now: Instant, lookup: impl FnOnce() -> Result<R, String> + Send + 'static) -> u64 {
        self.start_with(ctx, now, |tx| {
            let spawned = std::thread::Builder::new().name("npub-join".into()).spawn(move || {
                // Nobody listening (cancelled or replaced) is fine: the answer is dropped.
                let _ = tx.send(lookup());
            });
            // A thread that could not start drops the sender with it: the poll says the search stopped.
            if let Err(e) = spawned {
                log::error!("[join] could not start the server search: {e}");
            }
        })
    }

    /// The attempt under way, if any.
    #[cfg(test)]
    fn current(&self) -> Option<u64> {
        self.current.as_ref().map(|a| a.id)
    }

    /// Poll the attempt, once a frame. `shown` is the attempt the lobby's Connecting window is for (`None`
    /// with no such window): an attempt whose window is gone is let go unread. A finished attempt is over.
    pub(crate) fn poll(&mut self, shown: Option<u64>, now: Instant) -> Poll<R> {
        let Some(attempt) = self.current.as_ref() else {
            return Poll::Idle;
        };
        if shown != Some(attempt.id) {
            self.current = None;
            return Poll::LetGo;
        }
        let answer = match attempt.rx.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Disconnected) => Err(LOOKUP_STOPPED.to_string()),
            Err(mpsc::TryRecvError::Empty) if now.saturating_duration_since(attempt.started) >= ATTEMPT_CAP => {
                Err(NOT_FOUND_IN_TIME.to_string())
            }
            Err(mpsc::TryRecvError::Empty) => return Poll::Waiting,
        };
        let attempt = self.current.take().expect("checked above");
        Poll::Done(attempt.ctx, answer)
    }
}

/// What the Connecting window calls the operator: the player's own book's name for them, else a short npub.
fn book_name(operator_npub: &str) -> String {
    let name = match nostr::PublicKey::parse(operator_npub) {
        Ok(pk) => crate::plan_name::reader_name(&crate::contacts::load_local_book(), &pk.to_bytes()),
        Err(_) => crate::friends_ui::short_npub(operator_npub),
    };
    crate::display_text::sanitise(&name, 48, 192)
}

/// The press: start the lookup for `ctx` on the player's relays and return the Connecting window for it.
pub(crate) fn begin(joins: &mut NpubJoins, ctx: Ctx, relays: &[String]) -> MenuDialog {
    let name = book_name(&ctx.operator_npub);
    let npub = ctx.operator_npub.clone();
    let relays = relays.to_vec();
    log::info!("[join] looking for {npub}'s server on {} relays", relays.len());
    let attempt = joins.start(ctx, Instant::now(), move || lookup(&npub, &relays));
    MenuDialog::Connecting { attempt, name }
}

/// The lookup, on the attempt's worker: the relays are read by a one-thread runtime of its own (as
/// `native_join_sign_driver` does), bounded by `RESOLVE_CAP`.
fn lookup(operator_npub: &str, relays: &[String]) -> Result<ResolvedServer, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(crate::server_resolve_native::resolve_by_npub(operator_npub, relays))
}

impl crate::GameState {
    /// The join by npub under way, once a frame and never blocking: let go when its window is gone; once its
    /// lookup answers, the window closes and the join goes on as a press did, or the lobby says why not.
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

    /// Start an attempt whose sender the test holds.
    fn start(joins: &mut NpubJoins<u32>, address: &str, now: Instant) -> (u64, mpsc::Sender<Result<u32, String>>) {
        let mut held = None;
        let id = joins.start_with(ctx(address), now, |tx| held = Some(tx));
        (id, held.expect("the spawn was handed the sender"))
    }

    #[test]
    fn an_answer_ends_the_attempt_with_its_context() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx) = start(&mut joins, "axenstax://a", now);
        assert_eq!(joins.poll(Some(id), now), Poll::Waiting);
        tx.send(Ok(42)).unwrap();
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Ok(42)));
        assert_eq!(joins.current(), None, "a finished attempt is over");
        assert_eq!(joins.poll(Some(id), now), Poll::Idle);
    }

    #[test]
    fn a_failed_lookup_ends_the_attempt_with_its_reason() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx) = start(&mut joins, "axenstax://a", now);
        tx.send(Err("no relay answered".into())).unwrap();
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Err("no relay answered".into())));
    }

    #[test]
    fn a_closed_window_lets_the_attempt_go_and_its_late_answer_is_dropped() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (_id, tx) = start(&mut joins, "axenstax://a", now);
        // Cancel, Escape or Back: the lobby has no Connecting window any more.
        assert_eq!(joins.poll(None, now), Poll::LetGo);
        assert!(tx.send(Ok(1)).is_err(), "nobody is listening for the late answer");
        assert_eq!(joins.poll(None, now), Poll::Idle, "nothing comes of it");
    }

    #[test]
    fn a_window_for_another_attempt_lets_this_one_go() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx) = start(&mut joins, "axenstax://a", now);
        tx.send(Ok(1)).unwrap();
        // Even with its answer waiting, an attempt whose window is not shown never finishes.
        assert_eq!(joins.poll(Some(id + 1), now), Poll::LetGo);
        assert_eq!(joins.poll(Some(id), now), Poll::Idle);
    }

    #[test]
    fn a_lookup_that_never_answers_runs_out_of_time() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, _tx) = start(&mut joins, "axenstax://a", now);
        assert_eq!(joins.poll(Some(id), now + ATTEMPT_CAP - Duration::from_millis(1)), Poll::Waiting);
        assert_eq!(
            joins.poll(Some(id), now + ATTEMPT_CAP),
            Poll::Done(ctx("axenstax://a"), Err(NOT_FOUND_IN_TIME.to_string()))
        );
        assert!(ATTEMPT_CAP > crate::server_resolve_native::RESOLVE_CAP, "the lookup's own cap answers first");
    }

    #[test]
    fn a_worker_that_stops_without_an_answer_ends_the_attempt() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (id, tx) = start(&mut joins, "axenstax://a", now);
        drop(tx);
        assert_eq!(joins.poll(Some(id), now), Poll::Done(ctx("axenstax://a"), Err(LOOKUP_STOPPED.to_string())));
    }

    #[test]
    fn a_second_attempt_replaces_the_first() {
        let now = Instant::now();
        let mut joins = NpubJoins::<u32>::default();
        let (first, tx_first) = start(&mut joins, "axenstax://a", now);
        let (second, tx_second) = start(&mut joins, "axenstax://b", now);
        assert_ne!(first, second);
        assert_eq!(joins.current(), Some(second), "one attempt at a time");
        assert!(tx_first.send(Ok(1)).is_err(), "the first attempt's answer goes nowhere");
        assert_eq!(joins.poll(Some(second), now), Poll::Waiting);
        tx_second.send(Ok(2)).unwrap();
        assert_eq!(joins.poll(Some(second), now), Poll::Done(ctx("axenstax://b"), Ok(2)));
    }

    #[test]
    fn a_real_worker_answers_through_the_poll() {
        let mut joins = NpubJoins::<u32>::default();
        let id = joins.start(ctx("axenstax://a"), Instant::now(), || Ok(5));
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match joins.poll(Some(id), Instant::now()) {
                Poll::Waiting if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
                other => {
                    assert_eq!(other, Poll::Done(ctx("axenstax://a"), Ok(5)));
                    break;
                }
            }
        }
    }

    #[test]
    fn the_window_words_are_plain() {
        assert_eq!(looking_for("Sam"), "Looking for Sam's server…");
        assert_eq!(
            crate::lan_host::join_failure_notice("axenstax://npub1x", NOT_FOUND_IN_TIME),
            "Couldn't join axenstax://npub1x: the server couldn't be found in time."
        );
    }
}
