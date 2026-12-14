//! Tier 3 S1 (spec §11.3) — packet 82, `HearthView`: the authority's half of the private Hearth
//! window. A joiner's `HearthRequest` is served on arrival in both inventory modes (it changes no
//! window, block or standing, so it has no place in the typed order, like a chat line); the
//! reply goes to that joiner alone and never rides the block views streamed to everyone.
//!
//! The body is built by `places::standing::view_body`, the one function a local seat's window
//! uses too. A view is open only while its Hearth stands under a standing Place and the body is
//! alive, in the world and within the reach a container open uses; the moment any of that stops
//! being true the joiner is sent `None` once and the view ends.

use super::*;
use crate::authorship::AuthorKey;
use crate::hearth_wire::{HearthOp, HearthReply, HearthRequest, HearthViewBody};
use crate::hearth_wire::GuestToken;
use crate::item_actions::ItemNote;
use crate::places::standing::{guests_of, local_seat_name, standing_key, standing_on, view_body, welcome, Actor, Body, Candidate, ViewInputs, WelcomeRefused};

impl HostedServer {
    /// The name the roster shows for `key` now: a joiner's display handle while it is in the
    /// world, a local seat's when it has one. `None` falls back to the name the world last saw.
    pub(crate) fn roster_name(&self, key: &AuthorKey) -> Option<String> {
        let named = |sp: &crate::server::ServerPlayer| (sp.is_in_world() && !sp.display_name.is_empty()).then(|| sp.display_name.clone());
        match key {
            AuthorKey::Npub(npub) => self
                .server
                .players
                .iter()
                .find(|sp| sp.server_simulated && verified_npub(sp.verified_pubkey).as_deref() == Some(npub.as_str()))
                .and_then(named),
            AuthorKey::Local(seat) => self.server.players.get(usize::from(*seat)).filter(|sp| !sp.server_simulated).and_then(named),
        }
    }

    /// Can joiner `i` look at the Hearth at `cell` now: in the world and alive, within the
    /// server's reach of a container open, the cell a Hearth that a standing Place names?
    fn hearth_view_stands(&self, i: usize, cell: [i32; 3]) -> bool {
        let Some(sp) = self.server.players.get(i) else { return false };
        sp.server_simulated
            && sp.is_present_and_alive()
            && crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell)
            && self.server.world.get_block(cell[0], cell[1], cell[2]) == crate::block::HEARTH
            && crate::places::protect::standing_hearth_at(&self.server.world.places, (cell[0], cell[1], cell[2])).is_some()
    }

    /// The window's body for joiner `i` at `cell`, or `None` when it cannot look.
    pub(crate) fn hearth_body_for(&self, i: usize, cell: [i32; 3]) -> Option<HearthViewBody> {
        if !self.hearth_view_stands(i, cell) {
            return None;
        }
        let place = crate::places::protect::standing_hearth_at(&self.server.world.places, (cell[0], cell[1], cell[2]))?;
        let viewer = self.joiner_standing_key(i);
        let names = |key: &AuthorKey| self.roster_name(key);
        let guests = guests_of(place, &self.guest_candidates()).into_iter().map(|g| (g.token, g.name)).collect();
        Some(view_body(
            place,
            &ViewInputs {
                viewer: viewer.as_ref(), current_name: &names, guests,
                standing_on: standing_on(&self.server.world),
                irrigated: crate::works::irrigation::reaches(&self.server.world, place.key),
            },
        ))
    }

    /// The bodies that might be guests of a place (T §11.3), the one candidate source of this
    /// authority (`HostedServer`: a lending host, `--solo-hosted`, a dedicated server): its players
    /// in the world. A local slot (`server_simulated` false) is `Seat { seat }` under
    /// `AuthorKey::Local(seat)`; a joiner with a verified key is `Joiner { slot, generation:
    /// attach_gen }` under its npub; a joiner with no verified key is never a candidate. The name is
    /// the roster's. `guests_of` is the one rule that picks guests from them, for the window's list
    /// and the Welcome's token check alike.
    pub(crate) fn guest_candidates(&self) -> Vec<Candidate> {
        let local_seats = self.server.players.iter().filter(|sp| !sp.server_simulated && sp.is_in_world()).count();
        self.server
            .players
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.is_in_world())
            .filter_map(|(slot, sp)| {
                let slot = u8::try_from(slot).ok()?;
                let (key, token, name) = if sp.server_simulated {
                    let npub = verified_npub(sp.verified_pubkey);
                    (standing_key(Body::Joiner { npub: npub.as_deref() })?, GuestToken::Joiner { slot, generation: sp.attach_gen }, sp.display_name.clone())
                } else {
                    // A local seat with no name goes by its seat label when the screen is shared.
                    let name = local_seat_name(Some(sp.display_name.clone()), slot, local_seats);
                    (standing_key(Body::Seat(slot))?, GuestToken::Seat { seat: slot }, name)
                };
                Some(Candidate { key: Some(key), token, name, pos: sp.player.pos, alive: !sp.combat.dead })
            })
            .collect()
    }

    /// Joiner `i`'s Welcome (T §7.3, §11.3), judged by the one authority function for Mirror and
    /// Strict alike: the asker alive in the world with a standing key, then `places::standing::welcome`
    /// with its candidates built now. `Err(WelcomeRefused)` is the one refusal (`ItemNote::NoSuchGuest`).
    pub(super) fn welcome_for_joiner(&mut self, i: usize, cell: [i32; 3], op: HearthOp) -> Result<(), WelcomeRefused> {
        let HearthOp::Welcome { token } = op else { return Err(WelcomeRefused) };
        let Some(sp) = self.server.players.get(i) else { return Err(WelcomeRefused) };
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return Err(WelcomeRefused);
        }
        let actor = Actor { key: self.joiner_standing_key(i), eye: sp.player.eye_pos(), joiner: true };
        let candidates = self.guest_candidates();
        let today = crate::shelf::day_of_tick(self.server.tick_counter);
        welcome(&mut self.server.world, cell, &actor, token, &candidates, today)
    }

    /// A Mirror joiner's `ItemAction::Hearth` (T §11.3): answered with an `ItemActionOutcome`,
    /// accepted or refused with the one note. Mirror keeps no row per request, so a repeat of the
    /// same request number is answered as it was (remembered per connection, the last few) and
    /// changes nothing more.
    pub(super) fn serve_hearth_item(&mut self, i: usize, seq: u32, cell: [i32; 3], op: HearthOp) {
        if i >= self.hearth_slots.len() {
            return;
        }
        let accepted = match self.hearth_slots[i].welcome_answered(seq) {
            Some(accepted) => accepted,
            None => {
                let accepted = self.welcome_for_joiner(i, cell, op).is_ok();
                self.hearth_slots[i].remember_welcome(seq, accepted);
                accepted
            }
        };
        if accepted {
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
        } else {
            self.refuse_item_action(i, seq, ItemNote::NoSuchGuest);
        }
    }

    fn send_hearth_reply(&self, i: usize, hearth: [i32; 3], incarnation: u64, view: Option<HearthViewBody>) {
        let reply = HearthReply { hearth, incarnation, view };
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::HearthView, &reply));
    }

    /// A joiner's `HearthRequest` (T §11.3). An `Open` is taken only above the highest incarnation
    /// taken and then closes the old view; it is answered at once, with a body or with `None`. A
    /// `Refresh` or `Close` that does not name the open view's Hearth and incarnation is ignored,
    /// and a `Refresh` is answered at most once per 20 ticks.
    pub(super) fn handle_hearth_request(&mut self, i: usize, req: &HearthRequest) {
        if i < self.num_local_players || i >= self.hearth_slots.len() {
            return;
        }
        let tick = self.server_tick;
        match req.op {
            HearthOp::Open => {
                if !self.hearth_slots[i].take_open(req.incarnation) {
                    return;
                }
                let body = self.hearth_body_for(i, req.hearth);
                if let Some(body) = &body {
                    self.hearth_slots[i].begin(req.hearth, req.incarnation, body.clone(), tick);
                }
                self.send_hearth_reply(i, req.hearth, req.incarnation, body);
            }
            HearthOp::Refresh => {
                if !self.hearth_slots[i].names_open(req.hearth, req.incarnation) || !self.hearth_slots[i].refresh_due(tick) {
                    return;
                }
                match self.hearth_body_for(i, req.hearth) {
                    Some(body) => {
                        self.hearth_slots[i].record_sent(body.clone(), tick);
                        self.send_hearth_reply(i, req.hearth, req.incarnation, Some(body));
                    }
                    None => self.close_hearth_view(i),
                }
            }
            HearthOp::Close => {
                if self.hearth_slots[i].names_open(req.hearth, req.incarnation) {
                    self.hearth_slots[i].end();
                }
            }
            // A Welcome changes standing, so it is a typed item action (`ItemAction::Hearth`); one that
            // arrives as a view request is ignored.
            HearthOp::Welcome { .. } => {}
        }
    }

    /// The open view ends and the joiner is told once (`None`).
    fn close_hearth_view(&mut self, i: usize) {
        if let Some((cell, incarnation)) = self.hearth_slots[i].open_view() {
            self.hearth_slots[i].end();
            self.send_hearth_reply(i, cell, incarnation, None);
        }
    }

    /// Joiner `i`'s open view, once per server tick: closed (`None`) when it can no longer look,
    /// else a fresh body when anything in it changed, at most once per 20 ticks.
    pub(super) fn tick_hearth_view(&mut self, i: usize) {
        let Some((cell, _)) = self.hearth_slots.get(i).and_then(|s| s.open_view()) else { return };
        if !self.hearth_view_stands(i, cell) {
            self.close_hearth_view(i);
            return;
        }
        let tick = self.server_tick;
        if !self.hearth_slots[i].push_window_open(tick) {
            return;
        }
        let Some(body) = self.hearth_body_for(i, cell) else {
            self.close_hearth_view(i);
            return;
        };
        if self.hearth_slots[i].changed(&body) {
            let incarnation = self.hearth_slots[i].open_view().map_or(0, |(_, n)| n);
            self.hearth_slots[i].record_sent(body.clone(), tick);
            self.send_hearth_reply(i, cell, incarnation, Some(body));
        }
    }

    /// Test-only: what slot `slot` holds open.
    #[cfg(test)]
    pub(crate) fn hearth_slot_for_test(&self, slot: usize) -> &crate::hearth_wire::HearthSlot {
        &self.hearth_slots[slot]
    }
}
