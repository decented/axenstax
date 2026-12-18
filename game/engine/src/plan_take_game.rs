//! Tier 3 S6b-1 (B6) — the game's side of a joined seat's take (`plan_take_client`): each frame the waiting
//! body is looked at and, when ready (nothing unsent ahead of it), sent at once inside the sign-in commit
//! (`PlanTakes::dispatch`), after the window ops logged before it; its outcome and grant are applied through the
//! copy record. Native only.

use crate::plan_take_client::{Answered, Gate, GrantFate};

/// How long a verified body may wait for its take: the host's offer life (`hosted_server::plan_body`).
pub(crate) const TAKE_WAIT_TICKS: u64 = crate::hosted_server::OFFER_LIFE_TICKS;

impl crate::GameState {
    /// Each frame, after the read's own frame: the copy record's time, then the take of a verified body.
    pub(crate) fn plan_take_frame(&mut self) {
        if self.players.is_empty() {
            return;
        }
        let Some(rc) = self.remote_client.as_mut() else { return };
        let now = rc.next_input_seq();
        self.plan_takes.frame(now, rc.connection_serial());
        let edits_unsent = !self.pending_block_changes.is_empty() || rc.has_carry_over() || rc.has_queued_requests();
        let ready = rc.is_connected() && !rc.is_parked() && rc.personal_ready() && !rc.pack_request_pending() && !edits_unsent;
        let (generation, _) = crate::signet::native_signer::binding_at();
        let checked = crate::signet::native_signer::Checked::at(generation);
        let gate = self.plan_takes.try_take(rc.plan_read_mut(), &self.players[0], &self.joiner_actions, ready, checked, now, TAKE_WAIT_TICKS);
        match gate {
            Gate::Wait => {}
            Gate::Stop(words) => self.plan_take_says(words),
            Gate::Send => {
                // Fix round (B4-B9 review): checked again and sent INSIDE the sign-in commit, never queued.
                let next_input = self.request_input_seq();
                let (remote, players, joiner_actions, edits) =
                    (&mut self.remote_client, &mut self.players, &mut self.joiner_actions, &self.pending_block_changes);
                let sent = self.plan_takes.dispatch(now, |pending, action| {
                    let rc = remote.as_mut()?;
                    let unsent = !edits.is_empty() || rc.has_carry_over() || rc.has_queued_requests();
                    if !rc.is_connected() || rc.is_parked() || !rc.personal_ready() || rc.pack_request_pending() || unsent {
                        return None;
                    }
                    let p = players.first_mut()?;
                    let hand = pending.hand;
                    let seq = joiner_actions.record(pending, next_input);
                    // The ops logged before it go first (nothing is unsent, so all of them), as `send_request` does.
                    for logged in p.crafting_ui.ops.take_before(None) {
                        rc.send_window_op(logged);
                    }
                    rc.send_request(crate::remote_client::Request::Item(crate::protocol::ItemActionPacket { seq, action, events_applied: 0, hand }));
                    Some(seq)
                });
                if let Err(words) = sent {
                    self.plan_take_says(words);
                }
            }
        }
    }

    fn plan_take_says(&mut self, words: &'static str) {
        if !words.is_empty() {
            self.toast = Some((words.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
        }
    }

    /// An item outcome at its turn: `true` when it was the copy record's (the ledger's entry, if it still has
    /// one, is released; nothing else applies it).
    pub(crate) fn plan_take_outcome(&mut self, out: &crate::protocol::ItemActionOutcomePacket) -> bool {
        if self.players.is_empty() {
            return false;
        }
        let root = crate::data_dir::data_root();
        match self.plan_takes.on_outcome(out, &mut self.players[0], &root) {
            Answered::NotOurs => false,
            Answered::Accepted { .. } => {
                let _ = self.joiner_actions.take(out.seq);
                // S6b-2 fix F1 — the copy's verified mark row, so its later upload is still marked
                // (`plan_file::upload_body` vouches it from these tables). A key already bound to another design
                // is left as it is.
                for (key, row) in self.plan_takes.take_rows() {
                    self.world.plan_tables.marks.entry(key).or_insert(row);
                }
                true
            }
            Answered::Refused(words) => {
                let _ = self.joiner_actions.take(out.seq);
                self.plan_take_says(words);
                true
            }
        }
    }

    /// A grant at its turn: `Some(unfit)` when the copy record answered it (its Plan from the record's body, or
    /// another marker at its event dropped and counted applied); `None` for the usual path.
    pub(crate) fn plan_take_grant(&mut self, grant: &crate::protocol::InventoryGrantPacket) -> Option<u8> {
        match self.plan_takes.on_grant(grant) {
            GrantFate::NotOurs => None,
            GrantFate::Drop => {
                log::warn!("A Plan grant at the copy's event named another Plan; dropped");
                Some(0)
            }
            GrantFate::Plan(body) => {
                let stack = crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(body)), count: grant.count.max(1) };
                Some(self.players[0].inventory.add_item(stack).map_or(0, |rest| rest.count))
            }
        }
    }
}
