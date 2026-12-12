//! Tier 3 S9-9 (plan §S9-9; Spec W §4.2, §7) — packet 85, `WorkView`, and `ItemAction::Work`: the authority's half of
//! the joined Great Works window, on the Hearth pattern (`hearth_view.rs`). A joiner's `WorkRequest` is served on
//! arrival in both inventory modes; the reply goes to that joiner alone, reach-checked, at most once per 20 ticks for a
//! refresh, with a body of labels only (the keys behind a picker's slots stay here, in the seat's `WorkSlot`). The
//! moment the view can no longer stand the joiner is sent `None` once and the view ends.
//!
//! The plaque's body is `works::plaque::view_body` read on `Route::Joined`, the one function a local seat's window
//! uses; the stone's is the read-only lines of the local window (`works_ui`).

use super::*;
use crate::item_actions::ItemNote;
use crate::works::state::WorkKey;
use crate::works::plaque::{GarlandRefusal, RibbonRefusal, ThanksRefusal};
use crate::works_wire::{self, text, OfferKeys, WorkBody, WorkItemOp, WorkReply, WorkRequest, WorkTarget, WorkViewOp};

/// The stone window's line before a Work is chosen there.
pub(crate) const NONE_CHOSEN: &str = "No Great Work has been chosen at this stone.";

type Keys = OfferKeys;

fn list<T, const N: usize>(mut v: Vec<T>) -> crate::action_wire::BoundedList<T, N> {
    v.truncate(N);
    crate::action_wire::BoundedList::new(v).expect("truncated to the bound")
}

/// The stone window's read-only lines for the Work in row `at` (none: no Work chosen).
pub(crate) fn stone_lines(world: &crate::world::World, at: Option<usize>) -> (String, Vec<String>) {
    let Some(w) = at.and_then(|at| world.works.get(at)) else {
        return (crate::works_ui::TITLE.to_string(), vec![NONE_CHOSEN.to_string(), ItemNote::NotYet.toast().unwrap_or_default().to_string()]);
    };
    let Some(def) = crate::works::def::work(w.id) else { return (crate::works_ui::TITLE.to_string(), Vec::new()) };
    let mut lines = vec![format!("Chosen on day {}.", w.started_day)];
    if w.under_way() && let Some(line) = crate::works_ui::site_hint(w.id, w.stage) {
        lines.push(line.to_owned());
    }
    for (i, l) in crate::works_ui::stage_lines(def).into_iter().enumerate() {
        let now = w.under_way() && usize::from(w.stage) == i;
        lines.push(if now { format!("{l} (under way)") } else { l });
    }
    if !w.under_way() {
        lines.push("Raised.".to_string());
    }
    let at = at.unwrap_or_default();
    if let Some(k) = crate::works::sockets::view(world, at, None) {
        lines.extend(crate::works_ui::keystone_lines(&k));
    }
    if let Some(g) = crate::works::garden::view(world, at) {
        lines.push(crate::works_ui::garden_line(&g));
    }
    (def.name.clone(), lines)
}

impl HostedServer {
    /// Can joiner `i` look at `target` now: present and alive, the cell within the server's container reach, and the
    /// block the target names standing there (a plaque only while a Work names it).
    fn work_view_stands(&self, i: usize, target: WorkTarget) -> bool {
        let Some(sp) = self.server.players.get(i) else { return false };
        let c = target.cell();
        let block = self.server.world.get_block(c[0], c[1], c[2]);
        sp.server_simulated
            && sp.is_present_and_alive()
            && crate::works_wire::view_in_reach(target, sp.player.eye_pos(), sp.player.pos, self.plaque_stone(target), true)
            && match target {
                WorkTarget::Stone(_) => block == crate::block::WORK_STONE,
                WorkTarget::Plaque(_) => block == crate::block::WORK_PLAQUE && crate::works::plaque::at_plaque(&self.server.world, (c[0], c[1], c[2])).is_some(),
                WorkTarget::Ribbon(_) => block == crate::block::RIBBON,
            }
    }

    /// The stone of the raised Work whose plaque `target` names (none for any other target).
    fn plaque_stone(&self, target: WorkTarget) -> Option<[i32; 3]> {
        let WorkTarget::Plaque(c) = target else { return None };
        let world = &self.server.world;
        let w = world.works.get(crate::works::plaque::at_plaque(world, (c[0], c[1], c[2]))?)?;
        Some([w.stone.0, w.stone.1, w.stone.2])
    }

    /// The body joiner `i` is shown for `target`, the keys behind its slots and the Work's Place incarnation (0 none),
    /// or `None` when it cannot look.
    pub(crate) fn work_body_for(&self, i: usize, target: WorkTarget, opening: u32) -> Option<(WorkBody, Keys, u32)> {
        if !self.work_view_stands(i, target) {
            return None;
        }
        let world = &self.server.world;
        let c = target.cell();
        let cell = (c[0], c[1], c[2]);
        let raw = crate::works::keys::joiner(self.server.players.get(i)?.verified_pubkey);
        Some(match target {
            WorkTarget::Stone(_) => {
                let at = world.works.at_stone(cell);
                let (name, mut lines) = stone_lines(world, at);
                // S9-9 piece 2a — in a Raise step, the count of hands (about the Work, never a person) and how to hold.
                if let Some(r) = at.and_then(|a| crate::works::raise::view(world, a, self.server.tick_counter, &self.server.works_bodies())) {
                    lines.extend(crate::works_ui::raise_lines(&r));
                }
                let inc = at.and_then(|a| world.works.get(a)).map_or(0, |w| w.incarnation);
                let body = WorkBody::Stone { name: text(&name), lines: list(lines.iter().map(|l| text(l)).collect()) };
                (body.trimmed(), OfferKeys::default(), inc)
            }
            WorkTarget::Plaque(_) => {
                let at = crate::works::plaque::at_plaque(world, cell)?;
                let w = world.works.get(at)?;
                let viewer = raw.as_ref().and_then(|r| crate::works::keys::participant(w, r));
                let b = crate::works::plaque::view_body(world, at, viewer.as_ref(), crate::works::names::Route::Joined)?;
                let mut to: Vec<(WorkKey, String)> = b.offer.as_ref().map(|o| o.to.clone()).unwrap_or_default();
                to.truncate(works_wire::MAX_OFFER);
                let mut thanks = b.thanks.clone();
                thanks.truncate(works_wire::MAX_THANKS_SHOWN);
                let parts: Vec<(u8, String)> = b.offer.as_ref().map(|o| o.parts.clone()).unwrap_or_default();
                // S9-9 piece 2b — a keyless joiner may leave one garland per visit (its connection's slot and attach
                // generation); a verified one is judged as a local seat's participant is.
                let may_garland = match viewer {
                    Some(_) => b.may_garland,
                    None => crate::works::plaque::may_garland_as(world, at, &crate::works::plaque::Giver::Joined { slot: i, generation: self.server.players.get(i)?.attach_gen }),
                };
                let body = WorkBody::Plaque {
                    name: text(&b.name),
                    finished_day: b.finished_day,
                    size_line: text(&b.size_line),
                    lines: list(b.lines.iter().map(|l| text(l)).collect()),
                    thanks: list(thanks.iter().map(|t| (text(&t.text), t.hung)).collect()),
                    to: list(to.iter().map(|(_, l)| text(l)).collect()),
                    parts: list(parts.iter().map(|(p, l)| (*p, text(l))).collect()),
                    garlands: u8::try_from(b.garlands.min(crate::works::plaque::GARLANDS_DRAWN)).unwrap_or(0),
                    may_garland,
                };
                let mut keys = OfferKeys {
                    to: to.into_iter().map(|(k, _)| k).collect(),
                    thanks_from: thanks.into_iter().map(|t| t.from).collect(),
                    rev: world.works.rev(at),
                };
                // S9-10a — the lists and the slots behind them are fitted to 8 KiB together; a cut list turns a
                // page with each opening (S9 merge review), so a reopening reaches what was left out.
                let body = body.fitted(&mut keys, opening);
                (body, keys, w.incarnation)
            }
            WorkTarget::Ribbon(_) => {
                let t = crate::works::plaque::ribbon_text(world, cell, crate::works::names::Route::Joined);
                (WorkBody::Ribbon { text: text(&t) }, OfferKeys::default(), 0)
            }
        })
    }

    fn send_work_reply(&self, i: usize, reply: &WorkReply) {
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::WorkView, reply));
    }

    /// A joiner's `WorkRequest`. An `Open` is taken only above the highest opening taken and ends the old view; it is
    /// answered at once, with a body or `None`. A `Refresh` or `Close` that does not name the open view is ignored, and
    /// a `Refresh` is answered at most once per 20 ticks.
    pub(super) fn handle_work_request(&mut self, i: usize, req: &WorkRequest) {
        if i < self.num_local_players || i >= self.work_slots.len() {
            return;
        }
        let tick = self.server_tick;
        match req.op {
            WorkViewOp::Open => {
                if !self.work_slots[i].take_open(req.opening) {
                    return;
                }
                let (body, offer, incarnation) = match self.work_body_for(i, req.target, req.opening) {
                    Some((body, keys, inc)) => {
                        let offer = self.work_slots[i].begin(req.target, inc, req.opening, body.clone(), keys, tick);
                        (Some(body), offer, inc)
                    }
                    None => (None, 0, 0),
                };
                self.send_work_reply(i, &WorkReply { target: req.target, incarnation, opening: req.opening, offer, body });
            }
            WorkViewOp::Refresh => {
                if !self.work_slots[i].names_open(req.target, req.opening) || !self.work_slots[i].refresh_due(tick) {
                    return;
                }
                match self.work_body_for(i, req.target, req.opening) {
                    // S9-10a — the Work under the view is another incarnation's now: the opening closes.
                    Some((_, _, inc)) if self.incarnation_moved(i, inc) => self.close_work_view(i),
                    Some((body, keys, inc)) => {
                        let offer = self.work_slots[i].record_sent(body.clone(), keys, tick);
                        self.send_work_reply(i, &WorkReply { target: req.target, incarnation: inc, opening: req.opening, offer, body: Some(body) });
                    }
                    None => self.close_work_view(i),
                }
            }
            WorkViewOp::Close => {
                if self.work_slots[i].names_open(req.target, req.opening) {
                    // S9-10a — a typed op under this opening still waiting in the seat's queue (a Strict
                    // `HangRibbon` behind a spent item budget) keeps its view until it is judged.
                    if self.queued_work_under(i, req.opening) {
                        self.work_slots[i].close_after_queue();
                    } else {
                        self.work_slots[i].end();
                    }
                }
            }
        }
    }

    /// Is joiner `i`'s open view on another incarnation than `inc`, the one its target reads now (S9-10a)?
    fn incarnation_moved(&self, i: usize, inc: u32) -> bool {
        self.work_slots.get(i).and_then(|s| s.open()).is_some_and(|o| o.incarnation != inc)
    }

    /// Does joiner `i`'s typed action queue still hold an `ItemAction::Work` under `opening` (S9-10a)?
    fn queued_work_under(&self, i: usize, opening: u32) -> bool {
        let Some(q) = self.server.players.get(i).and_then(|sp| sp.action_queue.as_ref()) else { return false };
        q.iter().any(|queued| {
            crate::action_wire::ActionPacket::decode(&queued.payload).is_ok_and(|p| {
                matches!(&p.intent, crate::action_wire::ActionIntent::Item(req)
                    if matches!(req.action, protocol::ItemAction::Work { opening: o, .. } if o == opening))
            })
        })
    }

    /// The open view ends and the joiner is told once (`None`).
    fn close_work_view(&mut self, i: usize) {
        let Some(o) = self.work_slots.get(i).and_then(|s| s.open()).cloned() else { return };
        self.work_slots[i].end();
        if let Some(target) = o.target {
            self.send_work_reply(i, &WorkReply { target, incarnation: o.incarnation, opening: o.opening, offer: o.offer, body: None });
        }
    }

    /// Joiner `i`'s open view, once per server tick: closed when it can no longer stand, else a fresh body when
    /// anything in it changed, at most once per 20 ticks.
    pub(super) fn tick_work_view(&mut self, i: usize) {
        let Some(target) = self.work_slots.get(i).and_then(|s| s.open()).and_then(|o| o.target) else { return };
        // S9-10a — a view the client closed stands only while an op under it waits; it ends silently after.
        if self.work_slots[i].closing() {
            let opening = self.work_slots[i].open().map_or(0, |o| o.opening);
            if !self.queued_work_under(i, opening) {
                self.work_slots[i].end();
            }
            return;
        }
        if !self.work_view_stands(i, target) {
            self.close_work_view(i);
            return;
        }
        let tick = self.server_tick;
        if !self.work_slots[i].push_window_open(tick) {
            return;
        }
        let opening = self.work_slots[i].open().map_or(0, |o| o.opening);
        let Some((body, keys, inc)) = self.work_body_for(i, target, opening) else {
            self.close_work_view(i);
            return;
        };
        // S9-10a carry-in (Codex S9-9 minor 1) — a replacement Work under a new Place incarnation is never shown
        // under the old opening (its buttons would fail the incarnation check): the opening closes, told once.
        if self.incarnation_moved(i, inc) {
            self.close_work_view(i);
            return;
        }
        if self.work_slots[i].changed(&body, &keys) {
            let offer = self.work_slots[i].record_sent(body.clone(), keys, tick);
            self.send_work_reply(i, &WorkReply { target, incarnation: inc, opening, offer, body: Some(body) });
        }
    }

    /// Joiner `i`'s Work op, judged by the one authority function for Mirror and Strict alike. `Err` is the note.
    pub(super) fn work_op_for_joiner(&mut self, i: usize, stone: [i32; 3], opening: u32, op: WorkItemOp) -> Result<(), ItemNote> {
        let Some(sp) = self.server.players.get(i) else { return Err(ItemNote::LookAgain) };
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return Err(ItemNote::LookAgain);
        }
        match op {
            // A Work is started on the host's own screen (owner call 10).
            WorkItemOp::Pick(_) | WorkItemOp::BuildStage => return Err(ItemNote::NotYet),
            // A raised Work is not raised again (call 7).
            WorkItemOp::RaiseAgain => return Err(ItemNote::NotAgain),
            _ => {}
        }
        if let Some(offer) = op.offer()
            && !self.work_slots.get(i).is_some_and(|s| s.offer_stands(opening, offer))
        {
            return Err(ItemNote::LookAgain);
        }
        let (generation, raw, eye, feet) = (sp.attach_gen, crate::works::keys::joiner(sp.verified_pubkey), sp.player.eye_pos(), sp.player.pos);
        let cell = (stone[0], stone[1], stone[2]);
        match op {
            // S9-9 piece 2a — the joined Raise: one hold per participant, bound to this connection's visit (slot and
            // attach generation), kept by the 200-tick lease (the client refreshes every 100 ticks while held).
            WorkItemOp::RaiseHold => {
                let tick = self.server.tick_counter;
                return crate::works::raise::hold_joined(&mut self.server.world, i, generation, cell, feet, raw, tick).map_err(|r| match r {
                    crate::works::raise::JoinedHoldRefusal::NotRaising => ItemNote::NotRaising,
                    crate::works::raise::JoinedHoldRefusal::NoKey => ItemNote::SignInToHelp,
                    // Eight others hold it: nothing to say about them.
                    crate::works::raise::JoinedHoldRefusal::Full => ItemNote::LookAgain,
                    // S9-10a — a hold from beyond 12 blocks is never taken or refreshed.
                    crate::works::raise::JoinedHoldRefusal::TooFar => ItemNote::OutOfReach,
                });
            }
            WorkItemOp::RaiseLetGo => {
                crate::works::raise::release_joined(&mut self.server.world, i, generation);
                return Ok(());
            }
            _ => {}
        }
        // S9-9 piece 2b — the plaque's ops: judged on the seat's open plaque view under `opening` (`stone` is not
        // read for them), the Work in it still the incarnation the view was opened on, through the keyed cores a local
        // seat's window calls (`works::plaque`), as the key the server verified. A keyless joiner counts for nothing:
        // it may only leave its one garland a visit.
        if raw.is_none() && matches!(op, WorkItemOp::Thank { .. } | WorkItemOp::HangRibbon { .. }) {
            return Err(ItemNote::SignInToHelp);
        }
        let Some(open) = self.work_slots.get(i).and_then(|s| s.open()).filter(|o| o.opening == opening).cloned() else {
            return Err(ItemNote::LookAgain);
        };
        let Some(target @ WorkTarget::Plaque(p)) = open.target else { return Err(ItemNote::LookAgain) };
        if !self.work_view_stands(i, target) {
            return Err(ItemNote::LookAgain);
        }
        let world = &mut self.server.world;
        let Some(at) = crate::works::plaque::at_plaque(world, (p[0], p[1], p[2])).filter(|&at| world.works.get(at).is_some_and(|w| w.incarnation == open.incarnation)) else {
            return Err(ItemNote::LookAgain);
        };
        match op {
            WorkItemOp::Thank { to_slot, part, .. } => {
                let to = open.offered.get(usize::from(to_slot)).ok_or(ItemNote::LookAgain)?;
                let day = crate::shelf::day_of_tick(self.server.tick_counter);
                crate::works::plaque::thank_joined(world, at, open.rev, raw.as_ref(), to, part, day).map_err(thanks_note)
            }
            WorkItemOp::ThankWork => crate::works::plaque::give_garland_joined(world, at, raw.as_ref(), i, generation).map_err(garland_note),
            WorkItemOp::HangRibbon { thanks_slot, cell: on, face, .. } => {
                let from = open.thanks_from.get(usize::from(thanks_slot)).ok_or(ItemNote::LookAgain)?;
                let c = works_wire::beside(on, face).ok_or(ItemNote::NoRibbonHere)?;
                if !crate::container_window::container_in_server_reach(eye, c) {
                    return Err(ItemNote::OutOfReach);
                }
                let mode = self.server.play_mode;
                let gate = crate::works::plaque::RibbonEdit { creative: mode.is_creative(), edit: mode.can_edit_world(), on: (on[0], on[1], on[2]) };
                crate::works::plaque::place_ribbon_joined(world, at, open.rev, raw.as_ref(), from, (c[0], c[1], c[2]), gate).map_err(ribbon_note)?;
                // The block goes to joiners and to a lending host's screen, as a raising's cells do.
                self.server.pending_block_changes.push(protocol::BlockChange { x: c[0], y: c[1], z: c[2], new_block: crate::block::RIBBON, meta: 0 });
                Ok(())
            }
            // Answered above; never served here.
            WorkItemOp::Pick(_) | WorkItemOp::BuildStage | WorkItemOp::RaiseAgain | WorkItemOp::RaiseHold | WorkItemOp::RaiseLetGo => Err(ItemNote::LookAgain),
        }
    }

    /// A Mirror joiner's `ItemAction::Work`: answered with an `ItemActionOutcome`, accepted or refused with the note.
    pub(super) fn serve_work_item(&mut self, i: usize, seq: u32, stone: [i32; 3], opening: u32, op: WorkItemOp) {
        match self.work_op_for_joiner(i, stone, opening, op) {
            Ok(()) => {
                let out = protocol::ItemActionOutcomePacket {
                    seq,
                    accepted: true,
                    consume_held: 0,
                    note: ItemNote::None.to_wire(),
                    window_event: 0,
                    wear_held: false,
                    bite_after: 0,
                };
                self.send_item_outcome(i, &out);
            }
            Err(note) => self.refuse_item_action(i, seq, note),
        }
    }

    /// Test-only: what slot `slot` holds open.
    #[cfg(test)]
    pub(crate) fn work_slot_for_test(&self, slot: usize) -> &crate::works_wire::WorkSlot {
        &self.work_slots[slot]
    }
}

/// A joined thanks' refusal as the note it is answered with. Whatever the offer showed and the world no longer
/// holds is "look again"; the honest client never sends the rest.
fn thanks_note(r: ThanksRefusal) -> ItemNote {
    match r {
        ThanksRefusal::Given => ItemNote::AlreadyThanked,
        ThanksRefusal::NoRoom => ItemNote::NoRoomToRecord,
        ThanksRefusal::Keyless => ItemNote::SignInToHelp,
        ThanksRefusal::LookAgain | ThanksRefusal::SignedIn | ThanksRefusal::NotYours | ThanksRefusal::NotThankable => ItemNote::LookAgain,
    }
}

/// A joined Ribbon's refusal as its note: the cell or the edit gate is "it can't hang there".
fn ribbon_note(r: RibbonRefusal) -> ItemNote {
    match r {
        RibbonRefusal::NotHere | RibbonRefusal::ForeignPlot | RibbonRefusal::Commons | RibbonRefusal::NoEdit | RibbonRefusal::OnRail => ItemNote::NoRibbonHere,
        RibbonRefusal::NoRoom => ItemNote::NoRoomToRecord,
        RibbonRefusal::Keyless => ItemNote::SignInToHelp,
        RibbonRefusal::LookAgain | RibbonRefusal::SignedIn | RibbonRefusal::NotYours | RibbonRefusal::Hung => ItemNote::LookAgain,
    }
}

/// A joined garland's refusal as its note (one given already reads as the thanks left).
fn garland_note(r: GarlandRefusal) -> ItemNote {
    match r {
        GarlandRefusal::Given => ItemNote::AlreadyThanked,
        GarlandRefusal::LookAgain | GarlandRefusal::SignedIn | GarlandRefusal::OnTheList => ItemNote::LookAgain,
    }
}
