//! C3d run 6 — typed block edits in Strict: a plain placement and a mined
//! break, judged from the server's own copy of the joiner's window, never
//! from the hand or tool its client claims. The world half is the shared
//! `apply_edit_world` / `finish_edit_world` the Mirror path runs.
use super::*;
use crate::action_identity::{ActionFate, ActionHeader};
use crate::strict_admission::{RefusalKind, StrictTeardown};
use crate::window_events::{StrictStageError, WindowEvent};

// C3d run 7 — the classification (`judge`) and the window halves
// (`place_window`, `break_window`) moved to `crate::strict_edits`, shared
// with the client, which routes an edit typed exactly when its own window
// judges Place or Break and predicts with the same window halves.
use crate::strict_edits::{break_window, judge, place_window, StrictEdit};

impl HostedServer {
    /// Refuse a typed edit: the sender's predicted cell is put back by the
    /// existing block-correction path, then the typed `Refused` row and the
    /// correction that must follow it (`refuse_typed_action`).
    fn refuse_strict_edit(&mut self, i: usize, action: ActionHeader, change: &protocol::BlockChange, budget: &mut EditTickBudget, why: &str, kind: RefusalKind) -> bool {
        self.refuse_strict_edit_as(i, action, change, budget, why, kind, false)
    }

    /// [`Self::refuse_strict_edit`], `protection`: the refusal is for a protected block (the
    /// guest rule, Commons, `Protected`, `NotOfThisPlace`), whose block undo is the same but whose
    /// window correction is coalesced and uncounted (`refuse_typed_action_protected`).
    #[allow(clippy::too_many_arguments)]
    fn refuse_strict_edit_as(&mut self, i: usize, action: ActionHeader, change: &protocol::BlockChange, budget: &mut EditTickBudget, why: &str, kind: RefusalKind, protection: bool) -> bool {
        log::debug!("Strict edit at ({}, {}, {}) refused: {why}", change.x, change.y, change.z);
        let cells = self.edit_cells(change);
        self.send_back_refused_edit(change, budget);
        if protection {
            self.refuse_typed_action_protected(i, action, &cells, kind);
        } else {
            self.refuse_typed_action_at(i, action, &cells, kind);
        }
        false
    }

    /// Run 9 (run-6 review LOW-3) — the world cells an `Edit`'s result row
    /// carries (Decision 12's server-known footprint): its own cell, and a
    /// door's pair — the live matching half when the server's cell is a door
    /// (`send_back_refused_edit`'s rule), the cell above for a door placement.
    /// Playtest 12-01 (P3) — a bed's too: the live other half (`two_cell`), the head a foot
    /// placement derives.
    pub(super) fn edit_cells(&self, bc: &protocol::BlockChange) -> Vec<[i32; 3]> {
        use crate::block_shape::is_door;
        let world = &self.server.world;
        let mut cells = vec![[bc.x, bc.y, bc.z]];
        let current = world.get_block(bc.x, bc.y, bc.z);
        if crate::two_cell::is_two_cell(current) {
            if let Some(pair) = self.live_pair([bc.x, bc.y, bc.z]) {
                cells.push(pair);
            }
            // S11b G3a (item 2) — a bed placed over a bed half: its own predicted head too.
            if crate::bed::is_bed(current)
                && crate::bed::is_bed(bc.new_block)
                && let Some(head) = crate::bed::placed_head([bc.x, bc.y, bc.z], bc.meta).filter(|h| !cells.contains(h))
            {
                cells.push(head);
            }
        } else if is_door(bc.new_block) && let Some(y) = bc.y.checked_add(1) {
            cells.push([bc.x, y, bc.z]);
        } else if let Some(head) = self.derived_bed_head(bc, current) {
            cells.push(head);
        }
        cells
    }

    /// One typed Strict edit at the queue head. Every check, the window
    /// staging, the event and result reservations and the grant packets
    /// precede the first effect; then the world, raw R, the numbered grants
    /// and the terminal row commit together. `false` stops this tick's queue.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn serve_strict_edit(&mut self, i: usize, action: ActionHeader, change: &protocol::BlockChange, hand: protocol::EditHand, mined: Option<&protocol::MinedBlock>, seen: (u16, u8), claim: bool, budget: &mut EditTickBudget) -> bool {
        let slot = usize::from(hand.0);
        // Decision 8: an invalid action slot refuses; no latest-slot fallback.
        if slot >= 9 { return self.refuse_strict_edit(i, action, change, budget, "invalid action slot", RefusalKind::Rule); }
        let held = self.server.players[i].inventory.slot(slot).map(|s| s.item.clone());
        let held_wire = held.as_ref().map_or((protocol::item_kind::EMPTY, 0), |item| crate::inventory::item_to_ref(item).to_wire());
        if let Err(why) = self.validate_block_edit(i, change, held_wire, slot) {
            // Tier 3 S1 (§3.1) — a refused Hearth edit is a stale-world refusal and one window
            // correction: the place the client's keyless preflight cannot see (step 5) decided.
            // `Claimed` is also a Commons Stone's or a Plot Marker's, so it counts only for a Hearth placed.
            let kind = match why {
                EditRefusal::NotOfThisPlace => RefusalKind::StaleWorld,
                // T §5.3: the client preflights a Stone Mill from the placed bits it holds, so a refusal
                // here is the server's world differing from the client's.
                EditRefusal::NeedsNaturalStone => RefusalKind::StaleWorld,
                // Playtest 12-01 (P3): the client checked the bed's head cell in its own world.
                EditRefusal::NoRoom => RefusalKind::StaleWorld,
                // A Great Work's socket someone else must set: the client holds no socket record.
                EditRefusal::Socket(_) => RefusalKind::StaleWorld,
                EditRefusal::Claimed if change.new_block == crate::block::HEARTH => RefusalKind::StaleWorld,
                // T §7.5: fire over a Hearth, or over a player-built block in a place (B2), which the
                // client's preflight cannot know is protected (it holds no author table).
                // Any other `Protected` refusal stays a rule refusal.
                EditRefusal::Protected
                    if change.new_block == crate::block::FIRE
                        && (crate::places::protect::is_cell_keyed(self.server.world.get_block(change.x, change.y, change.z))
                            || crate::places::protect::spares(&self.server.world, (change.x, change.y, change.z), None)) =>
                {
                    RefusalKind::StaleWorld
                }
                // T §7.5, the guest rule: a block another player placed, in a place the joiner is
                // not of. The client's preflight holds no author table and cannot know, so it is a
                // stale-world refusal, as a Commons refusal is not (that one a client can read).
                EditRefusal::SomeoneElsesBuild
                    if {
                        let key = self.joiner_standing_key(i);
                        let guest = |cell: [i32; 3]| {
                            crate::places::protect::guest_may_not_break(
                                &self.server.world,
                                (cell[0], cell[1], cell[2]),
                                key.as_ref(),
                                self.hearth_creative(),
                            )
                        };
                        // The cell itself, or the other half of a door that breaks with it.
                        guest([change.x, change.y, change.z])
                            || self.live_pair([change.x, change.y, change.z]).is_some_and(guest)
                    } =>
                {
                    RefusalKind::StaleWorld
                }
                _ => RefusalKind::Rule,
            };
            self.tell_refused_work_block(i, change, why);
            return self.refuse_strict_edit_as(i, action, change, budget, &format!("{why:?}"), kind, why.is_protection());
        }
        let old = self.server.world.get_block(change.x, change.y, change.z);
        let old_meta = self.server.world.meta_at(change.x, change.y, change.z);
        let edit = judge(old, change, mined, slot, held.as_ref(), self.hearth_creative(), Some(crate::strict_edits::Received { meta: old_meta, seen }));
        // The placement's free decision, kept for the world half below (a break never sets it).
        let mut placed_free = false;
        let (direct, grants, yielded): (Box<dyn FnOnce(&mut crate::window::WindowMut)>, Vec<crate::item::ItemStack>, bool) = match edit {
            StrictEdit::Refuse(why) => {
                let kind = if why == crate::strict_edits::DRIFT { RefusalKind::StaleWorld } else { RefusalKind::Rule };
                return self.refuse_strict_edit(i, action, change, budget, why, kind);
            }
            // C3d run 12 (Q11) — a server `Unsupported` is a refusal,
            // corrected. Run 13 (run-12 review LOW-5): it counts as a rule
            // refusal; only a real Drift (`judge`'s DRIFT) is stale-world.
            StrictEdit::Unsupported(why) => return self.refuse_strict_edit(i, action, change, budget, why, RefusalKind::Rule),
            StrictEdit::Place { slot } => {
                // Tier 3 S3 (C5b, T §11.3) — the free decision is made once, here, before the boxed closure,
                // and moved into it. Claimed free where the server finds the cell free (`places::free_here`
                // on its own world, as Mirror's `judge_free_claim`): free, the staged window takes nothing
                // and the free bit is set. Claimed free where it does not: refused, never paid (a stale-world
                // refusal: the block is put back, one window correction, as any refused Strict edit). Claimed
                // paid: paid, even where the cell is free. A claim on a mined break is never read.
                let free = claim && crate::places::free_here(&self.server.world, (change.x, change.y, change.z), change.new_block);
                if claim && !free {
                    return self.refuse_strict_edit(i, action, change, budget, "NotFree: the cell is not free for that block", RefusalKind::StaleWorld);
                }
                placed_free = free;
                (Box::new(move |v: &mut crate::window::WindowMut| { place_window(v.inv, slot, free); }), Vec::new(), false)
            }
            StrictEdit::Break { slot, tool } => {
                // C3d run 18 (Decision 20) — a door's (P3: a bed's) break derives its pair
                // once (`finish_edit_world` → `clear_pair`): the pair's
                // existing permission is preflighted before any effect.
                if let Some(pair) = self.live_pair([change.x, change.y, change.z])
                    && let Err(why) = self.cell_permitted(i, pair)
                {
                    return self.refuse_strict_edit_as(i, action, change, budget, &format!("door pair: {why:?}"), RefusalKind::Rule, why.is_protection());
                }
                // The yield's tier is the server-held tool's, never the claim.
                let Some(y) = self.joiner_break_yield(change, old, tool) else {
                    // Decision 19 Drift: the server's cell disagrees with the break
                    // (what `judge`'s Drift check leaves: a yielding block whose
                    // yield doesn't leave the change's block).
                    // Run 13 (run-12 review LOW-5): not `judge`'s DRIFT. Run 15
                    // (run-14 review LOW-2, revises run 14): stale-world only
                    // when the server's block id differs from the one the
                    // client acted on (a real Drift); a meta-only difference
                    // is a rule refusal (meta decides no yield today, and the
                    // client picks it). See `RefusalTally` on steering.
                    let kind = if old != seen.0 { RefusalKind::StaleWorld } else { RefusalKind::Rule };
                    return self.refuse_strict_edit(i, action, change, budget, "the server's cell doesn't break that way", kind);
                };
                let grants: Vec<_> = y.drops.into_iter().chain(y.gem).filter(|s| s.count > 0).collect();
                let wear: Box<dyn FnOnce(&mut crate::window::WindowMut)> = if tool.is_some() {
                    Box::new(move |v: &mut crate::window::WindowMut| { break_window(v.inv, slot); })
                } else { Box::new(|_: &mut crate::window::WindowMut| {}) };
                (wear, grants, true)
            }
        };
        let events: Box<[WindowEvent]> = grants.iter().cloned().map(WindowEvent::Grant).collect();
        let sp = &self.server.players[i];
        let after = match crate::window_events::stage_strict_edit(sp, &self.server.registry, direct, &events) {
            Ok(after) => after,
            Err(StrictStageError::Debt) => return self.strict_debt_at_staging(i, "edit"),
            Err(StrictStageError::RawUnrepresentable) => {
                self.send_back_refused_edit(change, budget);
                self.refuse_raw_unrepresentable(i, action);
                return false;
            }
            Err(StrictStageError::Unrepresentable) => return self.refuse_strict_edit(i, action, change, budget, "a place can't be represented exactly", RefusalKind::Rule),
            Err(_) => { self.pause_typed_action(i, StrictTeardown::FellBehind, "Edit source or pending fit is uncertain"); return false; }
        };
        let first = sp.window_events.last_number();
        let Some(included) = u32::try_from(events.len()).ok().and_then(|n| first.checked_add(n)) else {
            self.pause_typed_action(i, StrictTeardown::FellBehind, "Edit window event numbers are exhausted"); return false;
        };
        // Every grant packet is serialised before anything is reserved.
        let mut packets = Vec::with_capacity(grants.len());
        for (k, stack) in grants.iter().enumerate() {
            let Some(packet) = grant_packet(stack, first + 1 + k as u32) else {
                // C3d run 12 (Q12) — deterministic, so a retry would loop; a
                // refused break has zero effect (nothing is reserved yet).
                return self.refuse_strict_edit(i, action, change, budget, "the edit's yield can't be carried", RefusalKind::Rule);
            };
            packets.push(packet);
        }
        let wanted = events.len();
        let Ok(prepared) = crate::window_events::prepare_strict_events(&mut self.server.players[i], events) else {
            let detail = super::actions::reservation_detail(&self.server.players[i], wanted, "edit");
            self.pause_typed_action(i, StrictTeardown::FellBehind, &detail); return false;
        };
        debug_assert_eq!(prepared.last_number(), included);
        let cells = self.edit_cells(change);
        let Some(result) = self.prepare_typed_result_at(i, action, ActionFate::Accepted, included, &cells) else {
            prepared.abandon(&mut self.server.players[i]);
            self.pause_typed_action(i, StrictTeardown::FellBehind, "Edit result history is full"); return false;
        };
        // Effects: the world, raw R, the numbered yield, the terminal row.
        let now = self.server.tick_counter;
        // C3d run 12 (coordinator, run-11 review) — a typed crop harvest
        // leaves its replacement with the server's OWN cell meta (what an
        // honest client's harvest claims), never the client's `change.meta`.
        // Mirror still believes the claim (Spec 05).
        let applied = if yielded && change.new_block != crate::block::AIR { protocol::BlockChange { meta: old_meta, ..change.clone() } } else { change.clone() };
        let change = &applied;
        // Strict has no use-tagged edit today (a use's edit pauses a Strict session); when one is
        // added it goes through the same transformation skip (T §6.2): no use is passed here.
        // T §7.2: a paid Strict placement was paid for from the server's own window (`place_window`) and
        // earns a deed; a free one (C5b) took nothing and earns none; a Strict break (`yielded`) places
        // nothing. Nothing else reaches here.
        self.apply_edit_world(i, change, old, true, yielded, None, !yielded && !placed_free, placed_free);
        if yielded { crate::break_drops::mark_exposed_neighbours(&mut self.server.world, change.x, change.y, change.z, now); }
        let (inv, armour, offhand, cursor, grid) = after.into_parts();
        let sp = &mut self.server.players[i];
        sp.inventory = inv; sp.armour = armour; sp.offhand = offhand; sp.cursor = cursor; sp.craft_grid = grid;
        prepared.commit(sp, now);
        #[cfg(test)]
        super::actions::commit_fault::after_commit(sp);
        self.complete_typed_result(i, action, ActionFate::Accepted, result);
        self.finish_edit_world(i, change, old, old_meta, true, false);
        if placed_free {
            self.send_free_placement_note(i, change.new_block);
        }
        for packet in packets { self.send_to_joined_slot(i, &packet); }
        self.strict_fold_holds(i, "edit")
    }
}

