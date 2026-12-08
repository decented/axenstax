//! Tier 3 S6b-1 (B6) — a joined seat's take of the copy it has read and verified (`plan_copy_client`), its
//! outcome and its grant, on the client (plan §5.3, §5.4, Round 2 fixes 3 to 5). Native only.
//!
//! **The take** ([`PlanTakes::try_take`], each frame while a verified body waits). It is sent only when, in this
//! frame, the press's sign-in generation is still current, the personal window is ready and no pack action is
//! held, the ledger can afford it, a paid copy finds an unclaimed Blueprint Paper (`plan_copy::paper_at`), the
//! bag has a free slot, and the body is on disk and pinned as sent (`plan_store::pin_sent`: the body written or
//! checked, its folder synced, and a durable pin written, made here and only here). A take not ready yet waits,
//! at most the host's offer life from the last chunk; then "Look again".
//!
//! **The send** ([`PlanTakes::dispatch`], fix round of the B4-B9 review). The take goes out in the same frame,
//! inside the press's sign-in commit (`Checked::commit("plan copy take")`, which holds the publication lock):
//! the game's closure checks again that the link is connected and not parked, the personal window ready, no pack
//! action held and nothing unsent ahead of it (no edit, carried edit or queued request), sends the window ops
//! logged before it and then the take. It is never queued behind unsent edits: while anything is unsent the take
//! waits, so no deferred path (`flush_window_ops`) ever carries it.
//!
//! **The copy record.** A sent take becomes the record: the verified body, in memory, under the request's
//! number. Its outcome is applied by the record whether or not the ledger still holds the request (an eviction
//! cannot lose the debit): accepted with `consume_held == 1`, one paper is taken from the window as it is at
//! that event (`joiner_actions::take_owed_held`), the body is marked held and its pin goes (a held mark that
//! fails is tried again each frame, the pin kept meanwhile), and the folio gains an unmarked entry only under the
//! press's sign-in (`Checked::commit`); refused, the note's words, the pin goes and a body file this take wrote is
//! removed unless something else keeps it. The record then expects the Plan grant at the outcome's event + 1: one
//! naming its marker is resolved from the record's body (never a store lookup); one naming any other marker is
//! dropped and counted applied.
//!
//! **Uncertain takes (fix round 2).** A take that went and was not answered may have been paid for. Nothing
//! removes its body: when its record lapses, is let go past [`MAX_LAPSED_RECORDS`], or ends with its connection,
//! the pin stays on disk, and the body is kept until the Plan is found in the bag (`plan_store::settle_present`,
//! then held for good) or the pins' bound holds it for good. So no lapsed or uncertain take ever blocks another.
//!
//! **Round 2 fix 4.** A refusal is unnumbered, so the receive cap can drop it: a record that has heard nothing
//! [`COPY_RECORD_TICKS`] after its take lapses and frees the window. An accepted outcome is numbered and never
//! dropped, so a lapsed record still answers it when it comes late (Fix round, B4-B9 review blocker): the paper is
//! taken at its event and the grant is the record's body.

use crate::joiner_actions::{Asked, JoinerActions, Pending};
use crate::plan::PlanData;
use crate::plan_copy::CopyRefusal;
use crate::plan_copy_client::{PlanReadClient, Verified};
use crate::player_slot::PlayerSlot;
use crate::protocol::{InventoryGrantPacket, ItemAction, ItemActionOutcomePacket};
use crate::signet::native_signer::Checked;

/// Most lapsed records kept to answer a late outcome (fix round 2); past it the oldest is let go (its body stays
/// pinned on disk, and the ledger still pays its paper should its acceptance come).
pub const MAX_LAPSED_RECORDS: usize = 4;
/// A record that has heard no outcome this many ticks after its take clears by itself (60 s). Round 2 fix 4.
pub const COPY_RECORD_TICKS: u64 = 1_200;

/// What the frame's look at a waiting take decided.
#[derive(Debug)]
pub enum Gate {
    /// Nothing verified, or not ready yet.
    Wait,
    /// Stopped: the words for the plaque window (the verified body is dropped).
    Stop(&'static str),
    /// A take is staged: send it with [`PlanTakes::dispatch`] in this same frame.
    Send,
}

/// What a take's answer did.
#[derive(Debug, PartialEq, Eq)]
pub enum Answered {
    /// Not the record's request.
    NotOurs,
    /// Accepted: the paper taken (0 or 1), and whether the folio gained the entry.
    Accepted { paper: u8, folio: bool },
    /// Refused, with the note's words.
    Refused(&'static str),
}

/// What to do with a grant.
#[derive(Debug, PartialEq)]
pub enum GrantFate {
    /// Not the record's grant: the usual path.
    NotOurs,
    /// The record's Plan: apply it with this body.
    Plan(PlanData),
    /// At the record's event but not its Plan: dropped, counted applied.
    Drop,
}

struct Record {
    seq: u32,
    cell: [i32; 3],
    marker: [u8; 32],
    body: PlanData,
    /// A marked body's verified row (S6b-2 fix F1).
    row: Option<MarkedRow>,
    paid: bool,
    hotbar_slot: usize,
    checked: Checked,
    /// The body's "sent" pin while the take's answer is unknown (fix round 2).
    pin: Option<crate::plan_store::SentPin>,
    wrote: bool,
    sent_at: u64,
    /// The grant's event, once accepted.
    grant_at: Option<u32>,
    /// Heard nothing for [`COPY_RECORD_TICKS`]: it no longer holds the window, but still answers its own late
    /// outcome (an accepted one is numbered and arrives in the end; Fix round, B4-B9 review blocker).
    lapsed: bool,
}

/// The seat's takes (a `GameState` holds one: it outlives a connection, so a reconnect keeps the count).
#[derive(Default)]
pub struct PlanTakes {
    /// Sent takes: the one waiting (not lapsed), lapsed ones still waiting for a late answer (at most
    /// [`MAX_LAPSED_RECORDS`]), and an accepted one waiting for its grant.
    records: Vec<Record>,
    /// A take waiting for its number: built by [`Self::try_take`], sent and numbered by [`Self::dispatch`].
    staged: Option<Record>,
    /// The staged take's ledger entry and request.
    staged_send: Option<(Pending, ItemAction)>,
    /// The connection (`RemoteClient::connection_serial`) the records were sent on (fix round, B4-B9 review).
    connection: Option<u64>,
    /// Accepted takes whose held mark could not be written yet: tried again each frame, the pin kept meanwhile
    /// (fix round 2). Kept across connections.
    hold_due: Vec<(PlanData, crate::plan_store::SentPin)>,
    /// Accepted marked copies' verified rows, for the seat's tables ([`Self::take_rows`]; S6b-2 fix F1).
    rows_due: Vec<MarkedRow>,
}

/// A marked copy's verified mark row: its key and the row.
pub type MarkedRow = (crate::plan_mark::MarkKey, crate::plan_tables::MarkRow);

/// The words a refused take's note shows in the plaque window (a silent note says nothing).
pub fn note_words(note: crate::item_actions::ItemNote) -> &'static str {
    use crate::item_actions::ItemNote;
    match note {
        ItemNote::LookAgain => CopyRefusal::LookAgain.words(),
        ItemNote::OutOfReach => CopyRefusal::OutOfReach.words(),
        ItemNote::InventoryFull => CopyRefusal::NoRoom.words(),
        ItemNote::NothingToTake => CopyRefusal::NoPaper.words(),
        _ => "",
    }
}

impl PlanTakes {
    /// Is a take staged or answered-for (the window says "Taking a copy...")?
    pub fn busy(&self) -> bool {
        self.staged.is_some() || self.records.iter().any(|r| !r.lapsed)
    }

    /// The record's cell, while one waits.
    pub fn taking_at(&self) -> Option<[i32; 3]> {
        self.records.iter().find(|r| !r.lapsed).or(self.staged.as_ref()).map(|r| r.cell)
    }

    /// Look at the verified body waiting in `read` (plan §5.3). `ready` is the personal window ready and no pack
    /// action held; `checked` the sign-in as it is published now.
    #[allow(clippy::too_many_arguments)]
    pub fn try_take(
        &mut self,
        read: &mut PlanReadClient,
        slot: &PlayerSlot,
        ledger: &JoinerActions,
        ready: bool,
        checked: Checked,
        now: u64,
        offer_life: u64,
    ) -> Gate {
        if self.busy() {
            return Gate::Wait;
        }
        let Some(v) = read.verified() else { return Gate::Wait };
        // Fix round 3: a body let go without its take tells the host (a cancel), so its offer goes too.
        let stop = |read: &mut PlanReadClient, words: &'static str| {
            read.abandon_verified();
            Gate::Stop(words)
        };
        // Fix round (B4-B9 review): only in the window opening the read was made in. A window shut since (an
        // Escape between the last chunk and this frame) says nothing; one shut and opened again at the same
        // plaque is another opening, and looks again.
        if slot.pending_plaque.map(|c| [c.0, c.1, c.2]) != Some(v.cell) {
            return stop(read, "");
        }
        if slot.plaque_opening != v.opening {
            return stop(read, CopyRefusal::LookAgain.words());
        }
        if checked.generation() != v.generation {
            return stop(read, CopyRefusal::LookAgain.words());
        }
        let paid = !v.quote.free;
        let paper = crate::item::Item::Block(crate::block::BLUEPRINT_PAPER);
        let kind = Asked::PlanCopy { cell: v.cell, marker: v.quote.marker, paid };
        let held = paid.then_some(&paper);
        // The host's quote says paid and the window holds no paper: nothing to wait for.
        if paid && crate::plan_copy::paper_at(slot).is_none() {
            return stop(read, CopyRefusal::NoPaper.words());
        }
        if !ready || !ledger.can_afford(&slot.inventory, &slot.crafting_ui, &slot.offhand, kind, held) {
            if now.saturating_sub(v.at) > offer_life {
                return stop(read, CopyRefusal::LookAgain.words());
            }
            return Gate::Wait;
        }
        if paid && !ledger.can_spend(&slot.inventory, &slot.crafting_ui, &slot.offhand, &paper, 1) {
            return Gate::Wait;
        }
        if slot.inventory.free_slot_count() == 0 {
            return stop(read, CopyRefusal::NoRoom.words());
        }
        let there = crate::plan_store::file_present(v.quote.marker);
        let (pin, wrote) = match crate::plan_store::pin_sent(&v.body) {
            Ok((pin, stored)) => (pin, stored == crate::plan_store::Stored::Wrote),
            Err(e) => {
                log::warn!("plan copy: the body could not be stored: {e}");
                // Fix round 2: a file this call renamed into place whose folder sync then failed was never sent
                // for: it is cleared at once (unless something else keeps it), so it fills nothing.
                if !there && crate::plan_store::file_present(v.quote.marker) {
                    let _ = crate::plan_store::sweep_unheld(v.quote.marker);
                }
                return stop(read, CopyRefusal::NotSaved.words());
            }
        };
        // Round 2 fix 5, with the fix round (B4-B9 review): the sign-in is read again AT the send, under its lock
        // ([`Self::dispatch`]), so no sign-in is published between that check and the take going out.
        let Some(Verified { seq, cell, quote, body, row, .. }) = read.take_verified() else {
            let _ = crate::plan_store::unpin(&pin, wrote);
            return Gate::Wait;
        };
        let hotbar_slot = slot.hotbar_slot;
        self.staged = Some(Record {
            seq: 0,
            cell,
            marker: quote.marker,
            body,
            row,
            paid,
            hotbar_slot,
            checked,
            pin: Some(pin),
            wrote,
            sent_at: now,
            grant_at: None,
            lapsed: false,
        });
        let pending = Pending { kind, mob: None, hotbar_slot, held: held.cloned(), hand: crate::hands::Hand::Main };
        let action = ItemAction::PlanCopy {
            read_seq: seq,
            cell,
            marker: quote.marker,
            free: quote.free,
            hotbar_slot: u8::try_from(hotbar_slot).unwrap_or(u8::MAX),
        };
        self.staged_send = Some((pending, action));
        Gate::Send
    }

    /// Send the staged take (fix round, B4-B9 review): `send` records it in the ledger and puts it on the link,
    /// returning its number, or `None` (nothing sent) if the take is not ready to go at this moment. `Ok` with
    /// the number when it went out; `Err` with the words for the window when it did not.
    pub fn dispatch(&mut self, now: u64, send: impl FnOnce(Pending, ItemAction) -> Option<u32>) -> Result<u32, &'static str> {
        let (Some(checked), Some((pending, action))) = (self.staged.as_ref().map(|r| r.checked), self.staged_send.take()) else {
            self.staged = None;
            return Err("");
        };
        // The sign-in lock is held from the comparison through the send: `send` checks the take is still ready
        // (connected, the window ready, nothing held, nothing unsent ahead of it) and puts it on the link.
        match checked.commit("plan copy take", |_| send(pending, action)) {
            Ok(Some(seq)) => {
                self.sent(seq, now);
                Ok(seq)
            }
            Ok(None) | Err(_) => {
                if let Some(r) = self.staged.take() {
                    self.release(&r);
                }
                Err(CopyRefusal::LookAgain.words())
            }
        }
    }

    /// The staged take went out as request `seq` at `now`: it is the record.
    fn sent(&mut self, seq: u32, now: u64) {
        if let Some(mut r) = self.staged.take() {
            r.seq = seq;
            r.sent_at = now;
            self.records.push(r);
        }
    }

    /// A take known not to have been taken (refused, or never sent): its pin goes, and a body file it wrote goes
    /// too unless an accepted copy or another sent take anywhere keeps it (`plan_store::unpin`).
    fn release(&mut self, r: &Record) {
        if let Some(pin) = &r.pin {
            let _ = crate::plan_store::unpin(pin, r.wrote);
        }
    }

    /// An outcome, at its turn in the window. Taken whether or not the ledger still holds the request.
    pub fn on_outcome(&mut self, out: &ItemActionOutcomePacket, slot: &mut PlayerSlot, root: &std::path::Path) -> Answered {
        let Some(at) = self.records.iter().position(|r| r.seq == out.seq && r.grant_at.is_none()) else { return Answered::NotOurs };
        if !out.accepted {
            let r = self.records.remove(at);
            self.release(&r);
            let words = note_words(crate::item_actions::ItemNote::from_wire(out.note));
            return Answered::Refused(words);
        }
        let r = &mut self.records[at];
        let mut paper = 0;
        if r.paid && out.consume_held == 1 {
            let held = crate::item::Item::Block(crate::block::BLUEPRINT_PAPER);
            paper = crate::joiner_actions::take_owed_held(
                &mut slot.inventory,
                &mut slot.crafting_ui,
                &mut slot.offhand,
                r.hotbar_slot,
                crate::hands::Hand::Main,
                &held,
                1,
            );
        }
        r.grant_at = Some(out.window_event.wrapping_add(1));
        // Held: its file is made sure of and marked held, so no refused take in any copy of the game removes it;
        // the copy's Plan is found on a rejoin by it. Only then does its pin go; a mark that fails keeps the pin
        // and is tried again each frame (fix round 2).
        if let Some(pin) = r.pin.take() {
            match crate::plan_store::keep_held(&r.body) {
                Ok(()) => {
                    let _ = crate::plan_store::unpin(&pin, false);
                }
                Err(e) => {
                    log::warn!("plan copy: the accepted body could not be marked held yet: {e}");
                    let body = r.body.clone();
                    self.hold_due.push((body, pin));
                }
            }
        }
        let r = &self.records[at];
        // S6b-2 fix F1 — a marked copy keeps its verified row: the seat's tables vouch it on a later upload, and
        // the folio entry carries its mark.
        let mut vouch = crate::plan_tables::PlanTables::default();
        if let Some((key, row)) = r.row.clone() {
            vouch.marks.insert(key, row.clone());
            self.rows_due.push((key, row));
        }
        let entry = crate::folio::entry_for(&r.body, r.body.mark, &vouch);
        let folio = r
            .checked
            .commit("plan copy folio", |b| {
                let owner = b.and_then(|b| b.owner_bytes()).map_or(crate::persona_store::Owner::SignedOut, crate::persona_store::Owner::Persona);
                crate::folio::record(root, owner, entry)
            })
            .unwrap_or(false);
        Answered::Accepted { paper, folio }
    }

    /// The verified rows of marked copies accepted since the last call: the caller records them in the seat's
    /// tables (S6b-2 fix F1).
    pub fn take_rows(&mut self) -> Vec<MarkedRow> {
        std::mem::take(&mut self.rows_due)
    }

    /// A grant, at its turn in the window.
    pub fn on_grant(&mut self, grant: &InventoryGrantPacket) -> GrantFate {
        let Some(at) = self.records.iter().position(|r| r.grant_at == Some(grant.window_event)) else { return GrantFate::NotOurs };
        let r = self.records.remove(at);
        let ours = grant.item_kind == crate::protocol::item_kind::PLAN
            && crate::inventory::plan_from_wire(&grant.full_item)
                .is_some_and(|item| matches!(&item, crate::item::Item::Plan(stub) if crate::plan::marker(stub) == r.marker));
        if ours { GrantFate::Plan(r.body) } else { GrantFate::Drop }
    }

    /// Each frame: an accepted take's held mark not yet written is tried again; a record that has heard no outcome
    /// [`COPY_RECORD_TICKS`] after its take lapses: it no longer holds the window, but keeps its body and still
    /// answers a late outcome (an accepted one pays its paper and is granted from the body). Past
    /// [`MAX_LAPSED_RECORDS`] lapsed records the oldest is let go; its body stays pinned on disk.
    pub fn frame(&mut self, now: u64, connection: u64) {
        self.hold_due.retain(|(body, pin)| match crate::plan_store::keep_held(body) {
            Ok(()) => !crate::plan_store::unpin(pin, false),
            Err(_) => true,
        });
        // A record belongs to the connection it was sent on: a new one ends them all.
        if self.connection.is_some_and(|c| c != connection) {
            self.end_connection();
        }
        self.connection = Some(connection);
        for r in &mut self.records {
            if r.grant_at.is_none() && now.saturating_sub(r.sent_at) > COPY_RECORD_TICKS {
                r.lapsed = true;
            }
        }
        while self.records.iter().filter(|r| r.lapsed && r.grant_at.is_none()).count() > MAX_LAPSED_RECORDS {
            let at = self.records.iter().position(|r| r.lapsed && r.grant_at.is_none()).expect("counted");
            // Uncertain: its pin stays, so its body is never removed.
            self.records.remove(at);
        }
    }

    /// The connection the records were sent on ended (world exit, a dropped link, a new connection): every record
    /// and staged take goes, since nothing on a later connection answers them. A staged take never went, so its
    /// pin goes; a sent one's answer is unknown (it may have been paid for), so its pin and body stay.
    pub fn end_connection(&mut self) {
        self.connection = None;
        self.staged_send = None;
        if let Some(r) = self.staged.take() {
            self.release(&r);
        }
        self.records.clear();
    }
}
