//! Tier 3 S6b-2 (Agent 3) — the Plan Build panel's Auto for a joined seat (plan final §11, §4.3 step 2, §R.5b).
//! Native only: the web build has no joined play.
//!
//! The press is only noted where the panel draws ([`crate::GameState::choose_joined_auto_build`]); it is decided
//! at the end of the frame ([`crate::GameState::joined_build_frame`]):
//! - a Strict seat, a guest and an anchor out of reach (the host's own edit rule, from this seat's eye) send
//!   nothing and say why;
//! - otherwise the Plan goes up (packet 86) and the host answers with its price. A `Ready` whose digest equals the
//!   quote the panel painted sends `PlanBuild` in the same frame; any other `Ready` is painted as the host's price
//!   and kept, so the next press sends it;
//! - the build's own outcome closes the panel (accepted) or says why (refused, the panel stays: Guided is still
//!   one click away).
//!
//! A `PlanBuild` decided this way does not go at once (S6b-2 fix F2a): it waits, with its send-time prediction,
//! until Plan Copy's take rule lets it ([`crate::plan_build_client::build_may_go`]: nothing unsent ahead of it, no
//! pack flight live), so an older placement is paid first and a press during a pack flight never reaches the
//! host's disconnect arm. A wait past the host's offer life gives up with [`LOOK_AGAIN_LINE`].
//!
//! The panel closing (any way: Cancel, Escape, Guided, death) cancels its upload here; a handover drain cancels it
//! in `RemoteClient::begin_handover_drain`. The local Auto never comes here.

use crate::block::BlockId;
use crate::item_actions::ItemNote;
use crate::plan_upload_client::UploadAnswer;

/// A Strict seat's line (plan final §8, `a_strict_seat_cannot_auto_build`).
pub const STRICT_LINE: &str = "Auto build isn't open to this seat here. Use Guided.";
/// §R.5b — a build the host refused `LookAgain` (the offer was spent or something changed).
pub const LOOK_AGAIN_LINE: &str = "Something here changed. Look again.";
/// §4.3 step 2 — the client's reach gate.
pub const MOVE_CLOSER: &str = "Move closer to where it will stand.";
/// A press while this seat's builds are all still waiting for the host.
pub const WAITING_LINE: &str = "Your last build is still on its way.";

/// The panel's joined state (seat 0's; a `GameState` holds one).
#[derive(Debug, Default)]
pub struct JoinedBuildPanel {
    /// Auto was pressed this frame.
    press: bool,
    /// The panel (anchor, rot) the upload or the kept `Ready` is for.
    panel: Option<([i32; 3], u8)>,
    /// The live upload's seq.
    upload: Option<u32>,
    /// A `Ready` painted as the host's price: (upload seq, marker, rows).
    ready: Option<(u32, [u8; 32], Vec<(BlockId, u32)>)>,
    /// The `PlanBuild` sent: (request seq, the Plan's name).
    sent: Option<(u32, String)>,
    /// A `PlanBuild` decided and waiting for its turn on the link (F2a).
    deferred: Option<Deferred>,
}

/// A decided `PlanBuild` waiting for [`crate::plan_build_client::build_may_go`].
#[derive(Debug, PartialEq, Eq)]
pub struct Deferred {
    name: String,
    upload_seq: u32,
    marker: [u8; 32],
    rows: Vec<(BlockId, u32)>,
    /// Given up once the input seq passes this (the host's offer is gone by then).
    until: u64,
}

/// A deferred build's turn this frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn {
    /// Nothing deferred, or not yet.
    Wait,
    /// It may go now.
    Go(Deferred),
    /// It waited past the offer's life and is dropped.
    Expired,
}

impl JoinedBuildPanel {
    /// Hold a decided build until `now + OFFER_LIFE_TICKS`.
    fn defer(&mut self, name: &str, upload_seq: u32, marker: [u8; 32], rows: Vec<(BlockId, u32)>, now: u64) {
        let until = now.saturating_add(crate::hosted_server::OFFER_LIFE_TICKS);
        self.deferred = Some(Deferred { name: name.to_string(), upload_seq, marker, rows, until });
    }

    /// The deferred build's turn: dropped past its life, out when `ready`, else kept.
    fn turn(&mut self, ready: bool, now: u64) -> Turn {
        let Some(d) = self.deferred.as_ref() else { return Turn::Wait };
        if now > d.until {
            self.deferred = None;
            return Turn::Expired;
        }
        if !ready {
            return Turn::Wait;
        }
        self.deferred.take().map_or(Turn::Wait, Turn::Go)
    }
}

/// Does a `Ready`'s quote equal the one the panel painted (§11: then `PlanBuild` goes in the same frame)?
pub fn quote_matches(painted: &[(BlockId, u32)], rows: &[(BlockId, u32)]) -> bool {
    crate::plan_upload_wire::quote_digest(painted) == crate::plan_upload_wire::quote_digest(rows)
}

/// The panel's words for a refused `PlanBuild`.
pub fn build_refusal_words(note: ItemNote) -> &'static str {
    match note {
        ItemNote::LookAgain => LOOK_AGAIN_LINE,
        ItemNote::NotHere => STRICT_LINE,
        n => n.toast().unwrap_or("Couldn't build that here."),
    }
}

/// Why a press sends nothing, checked in this order: Strict, guest, reach (`None`: it may go).
pub fn press_gate(strict: bool, keyless: bool, may_build: Result<(), crate::plan_build_client::NotSent>) -> Option<&'static str> {
    if strict {
        return Some(STRICT_LINE);
    }
    if keyless {
        return ItemNote::SignInToBuild.toast();
    }
    match may_build {
        Ok(()) => None,
        Err(crate::plan_build_client::NotSent::OutOfReach) => Some(MOVE_CLOSER),
        Err(crate::plan_build_client::NotSent::Busy) => Some(WAITING_LINE),
    }
}

impl crate::GameState {
    /// The panel's Auto while joined: noted now, decided at the end of the frame.
    pub(crate) fn choose_joined_auto_build(&mut self, pidx: usize) {
        if pidx == 0 {
            self.joined_build.press = true;
        }
    }

    fn joined_build_line(&mut self, line: impl Into<String>) {
        self.toast = Some((line.into(), std::time::Instant::now() + std::time::Duration::from_secs(4)));
    }

    /// End of frame: the panel closing, the press, the host's answers, then a deferred build's turn.
    pub(crate) fn joined_build_frame(&mut self) {
        self.joined_build_decide();
        let Some(rc) = self.remote_client.as_ref() else { return };
        let ready = crate::plan_build_client::build_may_go(rc, !self.pending_block_changes.is_empty());
        match self.joined_build.turn(ready, rc.next_input_seq()) {
            Turn::Wait => {}
            Turn::Expired => self.joined_build_line(LOOK_AGAIN_LINE),
            Turn::Go(d) => {
                let (anchor, rot) = self.joined_build.panel.unwrap_or_default();
                let slot = self.players.first().map_or(0, |p| p.hotbar_slot as u8);
                match self.send_plan_build(d.upload_seq, anchor, rot, d.marker, slot, d.rows) {
                    Some(seq) => self.joined_build.sent = Some((seq, d.name)),
                    None => self.joined_build_line(crate::plan_upload_wire::UploadRefusal::NotNow.words()),
                }
            }
        }
    }

    fn joined_build_decide(&mut self) {
        let press = std::mem::take(&mut self.joined_build.press);
        let Some(rc) = self.remote_client.as_mut() else {
            self.joined_build = JoinedBuildPanel::default();
            return;
        };
        let choice = self.players.first().and_then(|p| p.pending_build_choice.clone());
        let now = choice.as_ref().map(|c| (c.1, c.2));
        // The panel closed or moved: its upload ends and its kept price goes.
        if self.joined_build.panel.is_some() && self.joined_build.panel != now {
            if self.joined_build.upload.take().is_some() {
                rc.cancel_plan_upload();
            }
            self.joined_build.ready = None;
            self.joined_build.deferred = None;
            self.joined_build.panel = None;
        }
        let answers = rc.plan_upload_mut().take_answers();
        let (strict, keyless) = (rc.inventory_mode == crate::action_identity::InventoryMode::Strict, rc.is_keyless());
        let Some((plan, anchor, rot, painted)) = choice else { return };
        if press && self.joined_build.upload.is_none() && self.joined_build.sent.is_none() && self.joined_build.deferred.is_none() {
            let p = &self.players[0];
            let may = self.plan_builds_client.may_build(p.player.eye_pos(), anchor, &p.inventory, p.hotbar_slot as u8);
            if let Some(line) = press_gate(strict, keyless, may) {
                return self.joined_build_line(line);
            }
            match self.joined_build.ready.take() {
                Some((seq, marker, rows)) if quote_matches(&painted, &rows) => {
                    return self.send_joined_build(&plan.name, seq, anchor, rot, marker, rows);
                }
                _ => {}
            }
            let Ok((blob, form)) = crate::plan_file::upload_body(&plan, &self.world.plan_tables) else {
                return self.joined_build_line(crate::plan_upload_wire::COULD_NOT_READ);
            };
            let slot = self.players[0].hotbar_slot as u8;
            match self.start_plan_build_upload(blob, form, anchor, rot, slot) {
                Ok(Some(seq)) => {
                    self.joined_build.upload = Some(seq);
                    self.joined_build.panel = Some((anchor, rot));
                }
                Ok(None) => self.joined_build_line(crate::plan_upload_wire::UploadRefusal::NotNow.words()),
                Err(why) => self.joined_build_line(press_gate(false, false, Err(why)).unwrap_or(MOVE_CLOSER)),
            }
        }
        for answer in answers {
            if Some(answer.seq()) != self.joined_build.upload {
                continue;
            }
            self.joined_build.upload = None;
            match answer {
                UploadAnswer::Ready { seq, marker, rows } if quote_matches(&painted, &rows) => {
                    self.send_joined_build(&plan.name, seq, anchor, rot, marker, rows);
                }
                UploadAnswer::Ready { seq, marker, rows } => {
                    // The host's price: painted on the panel and kept, so the next press sends it.
                    let line = crate::plan_ui::ghost_price_line(&rows, &self.registry);
                    if let Some(c) = self.players[0].pending_build_choice.as_mut() {
                        c.3 = rows.clone();
                    }
                    self.joined_build.ready = Some((seq, marker, rows));
                    self.joined_build_line(format!("The price has changed. {line} Choose again."));
                }
                UploadAnswer::Refused { why, detail, .. } => self.joined_build_line(why.words_with(detail)),
                UploadAnswer::Taken { .. } => {}
            }
        }
    }

    /// The build is decided: it waits for its turn ([`Self::joined_build_frame`], F2a); its prediction is made
    /// when it goes. The panel (anchor, rot) it is for is `joined_build.panel`.
    fn send_joined_build(&mut self, name: &str, upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], rows: Vec<(BlockId, u32)>) {
        let now = self.remote_client.as_ref().map_or(0, |rc| rc.next_input_seq());
        self.joined_build.panel = Some((anchor, rot));
        self.joined_build.defer(name, upload_seq, marker, rows, now);
    }

    /// A build record's answer, for the panel: accepted closes it, refused says why and leaves it open.
    pub(crate) fn joined_build_answered(&mut self, seq: u32, answered: &crate::plan_build_client::BuildAnswered) {
        use crate::plan_build_client::BuildAnswered;
        let Some((sent, name)) = self.joined_build.sent.take() else { return };
        if sent != seq {
            self.joined_build.sent = Some((sent, name));
            return;
        }
        match answered {
            BuildAnswered::Accepted { .. } | BuildAnswered::Covered => {
                self.joined_build_line(format!("Building «{}»…", crate::display_text::plan_name(&name)));
                if self.players.first().is_some_and(|p| p.pending_build_choice.is_some()) {
                    self.players[0].pending_build_choice = None;
                    self.capture_cursor();
                }
            }
            BuildAnswered::Refused { note, .. } => self.joined_build_line(build_refusal_words(*note)),
            BuildAnswered::NotOurs => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_build_client::NotSent;

    #[test]
    fn the_press_gate_is_strict_then_guest_then_reach() {
        assert_eq!(press_gate(true, true, Err(NotSent::OutOfReach)), Some(STRICT_LINE));
        assert_eq!(press_gate(false, true, Ok(())), Some("Sign in to build in someone else's world."));
        assert_eq!(press_gate(false, false, Err(NotSent::OutOfReach)), Some(MOVE_CLOSER));
        assert_eq!(press_gate(false, false, Err(NotSent::Busy)), Some(WAITING_LINE));
        assert_eq!(press_gate(false, false, Ok(())), None);
    }

    #[test]
    fn a_refused_build_says_look_again_strict_or_the_notes_own_words() {
        assert_eq!(build_refusal_words(ItemNote::LookAgain), "Something here changed. Look again.");
        assert_eq!(build_refusal_words(ItemNote::NotHere), "Auto build isn't open to this seat here. Use Guided.");
        assert_eq!(build_refusal_words(ItemNote::TooManyBuilds), ItemNote::TooManyBuilds.toast().unwrap());
        assert_eq!(build_refusal_words(ItemNote::NeedsMaterials), ItemNote::NeedsMaterials.toast().unwrap());
    }

    fn deferred_panel(now: u64) -> JoinedBuildPanel {
        let mut panel = JoinedBuildPanel::default();
        panel.defer("Hut", 3, [7; 32], vec![(crate::block::STONE, 4)], now);
        panel
    }

    /// F2a (review major 4) — a build decided while an older placement is still unsent (or carried over) waits:
    /// it goes on the first frame nothing is ahead of it, so the placement reaches the host and is paid first.
    #[test]
    fn a_build_pressed_while_a_placement_is_pending_goes_after_it() {
        let mut panel = deferred_panel(10);
        assert_eq!(panel.turn(false, 11), Turn::Wait, "the placement is still ahead of it");
        assert_eq!(panel.turn(false, 12), Turn::Wait);
        let Turn::Go(d) = panel.turn(true, 13) else { panic!("it goes once nothing is ahead") };
        assert_eq!((d.upload_seq, d.marker, d.rows, d.name.as_str()), (3, [7; 32], vec![(crate::block::STONE, 4)], "Hut"));
        assert_eq!(panel.turn(true, 14), Turn::Wait, "once only");
    }

    /// F2a — a press during a pack flight is held (never sent into the host's disconnect arm) until the flight
    /// retires; held past the offer's life it is dropped with a line, not sent late.
    #[test]
    fn a_build_pressed_during_a_pack_flight_waits_for_it_or_gives_up() {
        let life = crate::hosted_server::OFFER_LIFE_TICKS;
        let mut panel = deferred_panel(10);
        assert_eq!(panel.turn(false, 10 + life), Turn::Wait, "the flight is live: held, up to the offer's life");
        assert!(matches!(panel.turn(true, 10 + life), Turn::Go(_)), "the flight retired: it goes");
        let mut panel = deferred_panel(10);
        assert_eq!(panel.turn(false, 11 + life), Turn::Expired);
        assert_eq!(panel.turn(true, 12 + life), Turn::Wait, "dropped, never sent late");
    }

    #[test]
    fn only_an_equal_quote_sends_in_the_same_frame() {
        let a = [(crate::block::STONE, 4)];
        assert!(quote_matches(&a, &a));
        assert!(!quote_matches(&a, &[(crate::block::STONE, 5)]));
        assert!(quote_matches(&[], &[]));
    }
}
