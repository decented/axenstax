//! Tier 3 S6b-2 (Agent 2b1) — a joined seat's build records: the client half of a joined auto-build's settlement
//! (plan final §5.2, §5.3, §R.1, §R.2), the S6b-1 copy-record pattern (`plan_take_client`). Native only.
//!
//! **The record.** Made when `PlanBuild` is sent: the exact rows from `Ready`, the request's seq, the anchor, the
//! `(generation, connection serial)` it was sent under, and `taken`: what the send-time prediction took from the
//! bag (§R.1: [`take_what_is_there`], the host's `plan::lock_rows` per row, short rows taking what is there). It
//! does not depend on the panel or on the ledger (`joiner_actions`): closing the panel, an eviction from the
//! ledger or a later press never touches it. At most [`MAX_BUILD_RECORDS`] exist.
//!
//! **The outcome, at its turn in the window inbox** ([`PlanBuildsClient::on_outcome`], asked before the ledger):
//! - numbered `N <= canonical_frontier`: a canonical window built after the lock was already installed and holds
//!   it, so the record ends without applying (applying again would charge twice);
//! - accepted otherwise: `rows - taken` is taken now (a shortfall takes what is there and logs `build_short`
//!   once); the inbox then notes N as applied;
//! - refused: `taken` goes back to the bag (what does not fit is left for the next canonical window: the host's
//!   copy never lost it).
//!
//! Any canonical install since the send drops the prediction (`taken` counts as empty): the installed bag no
//! longer holds it. A `Correction` is not a replacement (§R.2): it neither moves the frontier nor ends a record.
//! A record also ends without applying when its connection ends or the sign-in generation changes.

use crate::block::BlockId;
use crate::inventory::Inventory;
use crate::protocol::ItemActionOutcomePacket;

/// The most build records at once: one in flight per seat, bounded (§5.3).
pub const MAX_BUILD_RECORDS: usize = 2;

/// Take `rows` from `inv` in the host's order (`plan::lock_rows`, row by row), each row as much as is there.
/// Returns what was taken and the units missing.
pub fn take_what_is_there(rows: &[(BlockId, u32)], inv: &mut Inventory) -> (Vec<(BlockId, u32)>, u32) {
    let mut taken = Vec::new();
    let mut short = 0u32;
    for &(id, n) in rows {
        let have = crate::plan::inventory_block_count(inv, id).min(n);
        if have > 0 && crate::plan::lock_rows(&[(id, have)], inv).is_ok() {
            taken.push((id, have));
        }
        short = short.saturating_add(n - have);
    }
    (taken, short)
}

/// `rows - taken`, row by row.
fn rest(rows: &[(BlockId, u32)], taken: &[(BlockId, u32)]) -> Vec<(BlockId, u32)> {
    rows.iter()
        .filter_map(|&(id, n)| {
            let had: u32 = taken.iter().filter(|t| t.0 == id).map(|t| t.1).sum();
            let left = n.saturating_sub(had);
            (left > 0).then_some((id, left))
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Record {
    seq: u32,
    anchor: [i32; 3],
    rows: Vec<(BlockId, u32)>,
    taken: Vec<(BlockId, u32)>,
    generation: u64,
    connection: u64,
    /// `WindowInbox::canonical_installs` at the send: a later install dropped the prediction.
    installs: u64,
}

/// What a build's answer did.
#[derive(Debug, PartialEq, Eq)]
pub enum BuildAnswered {
    /// Not a record's request.
    NotOurs,
    /// Accepted: the units taken now, and the units the bag lacked (logged once as `build_short`).
    Accepted { took: u32, short: u32 },
    /// Accepted, but a canonical window at or above its number was already installed: nothing applied.
    Covered,
    /// Refused with this note: the units given back, and those that did not fit.
    Refused { note: crate::item_actions::ItemNote, back: u32, unfit: u32 },
}

/// Why a build was not sent.
#[derive(Debug, PartialEq, Eq)]
pub enum NotSent {
    /// [`MAX_BUILD_RECORDS`] are waiting.
    Busy,
    /// The anchor is out of reach by the edit rule (§4.3 step 2), or outside the world: nothing is uploaded.
    OutOfReach,
}

/// The seat's build records (a `GameState` holds one).
#[derive(Debug, Default)]
pub struct PlanBuildsClient {
    records: Vec<Record>,
    /// How many accepted builds found the bag short (each logged once).
    pub shorts: u32,
}

impl PlanBuildsClient {
    /// May a build be uploaded and sent at `anchor` (§4.3 step 2, the client's own check first)?
    pub fn may_build(&self, eye: glam::Vec3, anchor: [i32; 3], inv: &Inventory, hotbar_slot: u8) -> Result<(), NotSent> {
        if self.records.len() >= MAX_BUILD_RECORDS {
            return Err(NotSent::Busy);
        }
        if !crate::hosted_server::build_anchor_within_reach(eye, anchor, inv, hotbar_slot) {
            return Err(NotSent::OutOfReach);
        }
        Ok(())
    }

    /// Records waiting.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// `PlanBuild` went out as request `seq`: the record, with the lock predicted now (§R.1). `false` (and nothing
    /// taken) past [`MAX_BUILD_RECORDS`].
    #[allow(clippy::too_many_arguments)]
    pub fn sent(&mut self, seq: u32, anchor: [i32; 3], rows: Vec<(BlockId, u32)>, inv: &mut Inventory, generation: u64, connection: u64, installs: u64) -> bool {
        if self.records.len() >= MAX_BUILD_RECORDS {
            return false;
        }
        let (taken, _) = take_what_is_there(&rows, inv);
        self.records.push(Record { seq, anchor, rows, taken, generation, connection, installs });
        true
    }

    /// An outcome at its turn in the window inbox, with the inbox's `canonical_frontier` and `canonical_installs`.
    pub fn on_outcome(&mut self, out: &ItemActionOutcomePacket, inv: &mut Inventory, frontier: u32, installs: u64) -> BuildAnswered {
        let Some(at) = self.records.iter().position(|r| r.seq == out.seq) else { return BuildAnswered::NotOurs };
        let r = self.records.remove(at);
        let taken: &[(BlockId, u32)] = if r.installs == installs { &r.taken } else { &[] };
        if !out.accepted {
            let (mut back, mut unfit) = (0u32, 0u32);
            for &(id, mut n) in taken {
                while n > 0 {
                    let chunk = n.min(u32::from(u8::MAX));
                    let left = inv.add_item(crate::item::ItemStack::new_block(id, chunk as u8)).map_or(0, |s| u32::from(s.count));
                    back += chunk - left;
                    unfit += left;
                    n -= chunk;
                }
            }
            if unfit > 0 {
                log::warn!("joined build {}: {unfit} predicted units did not fit back; the next canonical window has them", r.seq);
            }
            return BuildAnswered::Refused { note: crate::item_actions::ItemNote::from_wire(out.note), back, unfit };
        }
        if out.window_event != 0 && out.window_event <= frontier {
            return BuildAnswered::Covered;
        }
        let (took, short) = take_what_is_there(&rest(&r.rows, taken), inv);
        let took = took.iter().map(|t| t.1).sum();
        if short > 0 {
            self.shorts += 1;
            log::warn!("build_short: joined build {} at {:?} found the bag {short} units short; the next canonical window corrects it", r.seq, r.anchor);
        }
        BuildAnswered::Accepted { took, short }
    }

    /// Each frame: a record sent on another connection or under another sign-in generation ends without applying.
    pub fn frame(&mut self, generation: u64, connection: u64) {
        self.records.retain(|r| r.generation == generation && r.connection == connection);
    }

    /// The connection ended: every record goes, unapplied.
    pub fn end_connection(&mut self) {
        self.records.clear();
    }
}

impl crate::GameState {
    /// Each frame: records of another connection or sign-in generation end unapplied; none while not joined.
    pub(crate) fn plan_build_frame(&mut self) {
        match self.remote_client.as_ref() {
            Some(rc) if !self.players.is_empty() => {
                let (generation, _) = crate::signet::native_signer::binding_at();
                self.plan_builds_client.frame(generation, rc.connection_serial());
            }
            _ => self.plan_builds_client.end_connection(),
        }
    }

    /// An item outcome at its turn: `true` when it was a build record's (the ledger's entry, if any, is released;
    /// nothing else applies it).
    pub(crate) fn plan_build_outcome(&mut self, out: &ItemActionOutcomePacket) -> bool {
        if self.players.is_empty() {
            return false;
        }
        let (frontier, installs) = (self.window_inbox.canonical_frontier, self.window_inbox.canonical_installs);
        let answered = self.plan_builds_client.on_outcome(out, &mut self.players[0].inventory, frontier, installs);
        self.joined_build_answered(out.seq, &answered);
        // A Great Work's stage, started from the joined stone window: that window is where its refusal is read.
        if let BuildAnswered::Refused { note, .. } = &answered
            && matches!(self.joiner_actions.kind_of(out.seq), Some(crate::joiner_actions::Asked::Work { .. }))
            && let Some(line) = crate::works_join_game::work_note_toast(*note, false)
        {
            self.toast = Some((line.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(2)));
        }
        settle_ledger(&answered, &mut self.joiner_actions, out.seq)
    }

    /// Start a Build upload at `anchor` (§4.3 step 2: the client's own reach check first; nothing is uploaded when
    /// it fails). The upload's seq, or why not.
    pub(crate) fn start_plan_build_upload(&mut self, blob: Vec<u8>, form_marker: [u8; 32], anchor: [i32; 3], rot: u8, hotbar_slot: u8) -> Result<Option<u32>, NotSent> {
        let Some(p) = self.players.first() else { return Ok(None) };
        self.plan_builds_client.may_build(p.player.eye_pos(), anchor, &p.inventory, hotbar_slot)?;
        let Some(rc) = self.remote_client.as_mut() else { return Ok(None) };
        let purpose = crate::plan_upload_wire::UploadPurpose::Build { anchor, rot, hotbar_slot };
        Ok(rc.open_plan_upload(purpose, blob, form_marker, crate::signet::native_signer::generation()))
    }

    /// Press `PlanBuild` for a `Ready` (§5.3): the request goes out after the window ops logged before it, and the
    /// record predicts the lock at once. Nothing is sent unless [`build_may_go`] (the panel defers the press until
    /// it does, F2a). The request's seq, or `None` (nothing sent).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_plan_build(&mut self, upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], hotbar_slot: u8, rows: Vec<(BlockId, u32)>) -> Option<u32> {
        let quote = crate::plan_upload_wire::quote_digest(&rows);
        let action = crate::protocol::ItemAction::PlanBuild { upload_seq, anchor, rot, marker, hotbar_slot, quote };
        self.send_locked_build(crate::joiner_actions::Asked::PlanBuild { anchor }, anchor, hotbar_slot, rows, action)
    }

    /// Start the stage build that the open window of the Foundation Stone at `stone` offers, at the price it showed: the
    /// same record as a Plan build's, so the blocks leave the bag at the press, and come back if the host says no. The
    /// request's seq, or `None` (nothing sent, [`Self::stage_build_may_go`]).
    pub(crate) fn send_stage_build(&mut self, stone: [i32; 3], opening: u32, offer: u32, rows: Vec<(BlockId, u32)>) -> Option<u32> {
        let action = crate::protocol::ItemAction::Work { stone, opening, op: crate::works_wire::WorkItemOp::BuildStage { offer } };
        let hotbar_slot = u8::try_from(self.players.first()?.hotbar_slot).unwrap_or(0);
        self.send_locked_build(crate::joiner_actions::Asked::Work { stone, plaque: false }, stone, hotbar_slot, rows, action)
    }

    /// May a stage build go on the link now (as a Plan build, [`build_may_go`])?
    pub(crate) fn stage_build_may_go(&self) -> bool {
        self.plan_builds_client.len() < MAX_BUILD_RECORDS
            && !self.pack_window_frozen(0)
            && self.remote_client.as_ref().is_some_and(|rc| build_may_go(rc, !self.pending_block_changes.is_empty()))
    }

    fn send_locked_build(&mut self, kind: crate::joiner_actions::Asked, anchor: [i32; 3], hotbar_slot: u8, rows: Vec<(BlockId, u32)>, action: crate::protocol::ItemAction) -> Option<u32> {
        if self.players.is_empty() || self.plan_builds_client.len() >= MAX_BUILD_RECORDS {
            return None;
        }
        let next_input = self.request_input_seq();
        let edits = !self.pending_block_changes.is_empty();
        let rc = self.remote_client.as_mut()?;
        if !build_may_go(rc, edits) {
            return None;
        }
        let p = &mut self.players[0];
        let pending = crate::joiner_actions::Pending {
            kind,
            mob: None,
            hotbar_slot: usize::from(hotbar_slot),
            held: None,
            hand: crate::hands::Hand::Main,
        };
        let seq = self.joiner_actions.record(pending, next_input);
        for logged in p.crafting_ui.ops.take_before(None) {
            rc.send_window_op(logged);
        }
        rc.send_request(crate::remote_client::Request::Item(crate::protocol::ItemActionPacket { seq, action, events_applied: 0, hand: crate::hands::Hand::Main }));
        let (generation, _) = crate::signet::native_signer::binding_at();
        let (connection, installs) = (rc.connection_serial(), self.window_inbox.canonical_installs);
        self.plan_builds_client.sent(seq, anchor, rows, &mut p.inventory, generation, connection, installs);
        Some(seq)
    }
}

/// S6b-2 fix F2a (review major 4) — may a `PlanBuild` go on the link now? Plan Copy's take rule
/// (`plan_take_game`): connected, not parked, the personal window ready, no pack flight live (the host drops a seat
/// whose item request arrives during one), and nothing unsent ahead of it (`edits`: block changes not yet handed
/// to the client; its carry-over; its queued requests), so an older placement is paid before the build.
pub(crate) fn build_may_go(rc: &crate::remote_client::RemoteClient, edits: bool) -> bool {
    rc.is_connected() && !rc.is_parked() && rc.personal_ready() && !rc.pack_request_pending() && !edits && !rc.has_carry_over() && !rc.has_queued_requests()
}

/// A build record's answer releases the ledger's entry, if it still has one (`true`: the record answered it).
pub(crate) fn settle_ledger(answered: &BuildAnswered, ledger: &mut crate::joiner_actions::JoinerActions, seq: u32) -> bool {
    if *answered == BuildAnswered::NotOurs {
        return false;
    }
    let _ = ledger.take(seq);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ItemStack;

    const STONE: BlockId = crate::block::STONE;

    fn bag(n: u8) -> Inventory {
        let mut inv = Inventory::new();
        if n > 0 {
            inv.add_item(ItemStack::new_block(STONE, n));
        }
        inv
    }

    fn out(seq: u32, accepted: bool, event: u32) -> ItemActionOutcomePacket {
        let note = if accepted { 0 } else { crate::item_actions::ItemNote::NeedsMaterials.to_wire() };
        ItemActionOutcomePacket { seq, accepted, consume_held: 0, note, window_event: event, wear_held: false, bite_after: 0 }
    }

    fn count(inv: &Inventory) -> u32 {
        crate::plan::inventory_block_count(inv, STONE)
    }

    #[test]
    fn the_client_predicts_the_lock_at_send_and_tops_up_at_accept() {
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(2));
        assert!(c.sent(5, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, 0));
        assert_eq!(count(&inv), 0, "the prediction took what was there");
        inv.add_item(ItemStack::new_block(STONE, 4));
        assert_eq!(c.on_outcome(&out(5, true, 9), &mut inv, 0, 0), BuildAnswered::Accepted { took: 1, short: 0 });
        assert_eq!(count(&inv), 3, "rows - taken was taken at the outcome");
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn a_refused_build_gives_the_prediction_back() {
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(5));
        c.sent(5, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, 0);
        let note = crate::item_actions::ItemNote::NeedsMaterials;
        assert_eq!(c.on_outcome(&out(5, false, 0), &mut inv, 0, 0), BuildAnswered::Refused { note, back: 3, unfit: 0 });
        assert_eq!(count(&inv), 5);
        // After a canonical install the prediction is gone from the bag: nothing is given back.
        c.sent(6, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, 0);
        assert_eq!(c.on_outcome(&out(6, false, 0), &mut inv, 4, 1), BuildAnswered::Refused { note, back: 0, unfit: 0 });
    }

    #[test]
    fn a_replace_installed_before_the_outcome_ends_the_record() {
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(3));
        c.sent(5, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, 0);
        let mut installed = bag(0); // the death Replace at M > N
        assert_eq!(c.on_outcome(&out(5, true, 9), &mut installed, 12, 1), BuildAnswered::Covered);
        assert_eq!(c.on_outcome(&out(5, true, 9), &mut installed, 12, 1), BuildAnswered::NotOurs, "ended");
        // Exactly at N is covered too.
        c.sent(7, [0; 3], vec![(STONE, 1)], &mut inv, 1, 1, 1);
        assert_eq!(c.on_outcome(&out(7, true, 12), &mut installed, 12, 1), BuildAnswered::Covered);
    }

    #[test]
    fn a_replace_numbered_below_n_does_not_end_the_record() {
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(3));
        c.sent(5, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, 0);
        // A Replace at 8 < N = 9, built before the lock: the bag holds the 3 again and the prediction is dropped.
        let mut installed = bag(3);
        assert_eq!(c.on_outcome(&out(5, true, 9), &mut installed, 8, 1), BuildAnswered::Accepted { took: 3, short: 0 });
        assert_eq!(count(&installed), 0);
    }

    #[test]
    fn a_correction_after_n_never_ends_the_record() {
        // A correction applies takes and gives only: it moves neither the frontier nor the install count.
        let mut inbox = crate::window_events::WindowInbox::default();
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(4));
        c.sent(5, [0; 3], vec![(STONE, 3)], &mut inv, 1, 1, inbox.canonical_installs);
        crate::plan::lock_rows(&[(STONE, 1)], &mut inv).unwrap(); // a correction's take at 10 > N
        assert_eq!(c.on_outcome(&out(5, true, 9), &mut inv, inbox.canonical_frontier, inbox.canonical_installs), BuildAnswered::Accepted { took: 0, short: 0 });
        assert_eq!(count(&inv), 0);
        inbox.note_canonical(3);
        inbox.note_canonical(2);
        assert_eq!((inbox.canonical_frontier, inbox.canonical_installs), (3, 2), "the frontier never goes back");
    }

    #[test]
    fn records_are_bounded_and_end_with_their_connection_or_generation() {
        let (mut c, mut inv) = (PlanBuildsClient::default(), bag(9));
        assert!(c.sent(1, [0; 3], vec![(STONE, 1)], &mut inv, 1, 1, 0));
        assert!(c.sent(2, [0; 3], vec![(STONE, 1)], &mut inv, 1, 2, 0));
        assert!(!c.sent(3, [0; 3], vec![(STONE, 1)], &mut inv, 1, 1, 0), "at most two");
        assert_eq!(count(&inv), 7, "a record not made predicts nothing");
        c.frame(1, 1);
        assert_eq!(c.len(), 1, "another connection's record ended");
        c.frame(2, 1);
        assert_eq!(c.len(), 0, "a generation change ends it");
        assert_eq!(count(&inv), 7, "an ended record applies and gives back nothing");
    }

    #[test]
    fn out_of_reach_is_refused_on_the_client_first() {
        let c = PlanBuildsClient::default();
        let inv = Inventory::new();
        let anchor = [10, 64, 0];
        let centre = glam::Vec3::new(10.5, 64.5, 0.5);
        let reach = crate::REACH_DISTANCE + 0.87 + 0.5; // the edit rule's empty-hand limit (`block_change_within_reach`)
        let eye = |d: f32| centre - glam::Vec3::new(d, 0.0, 0.0);
        assert_eq!(c.may_build(eye(reach - 0.01), anchor, &inv, 0), Ok(()));
        assert_eq!(c.may_build(eye(reach + 0.01), anchor, &inv, 0), Err(NotSent::OutOfReach), "nothing is uploaded");
        assert_eq!(c.may_build(centre, [30_000_001, 64, 0], &inv, 0), Err(NotSent::OutOfReach));
        assert_eq!(c.may_build(centre, [0, -1, 0], &inv, 0), Err(NotSent::OutOfReach));
    }
}
