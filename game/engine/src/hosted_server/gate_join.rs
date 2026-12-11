//! Tier 3 S12a (D6, D7) — the authority's half of a Gate join (`JoinRequestPacket::via_gate`).
//!
//! D6: a Gate join is seated only when the verified rider is one of this host's current Kin/Kith contacts
//! and the world's working arch names them (`gates::line_for_rider`, the lamp's own predicate). The check
//! runs in the join handshake after the doors verdict and the Keep hold and before the twin search, so a
//! refusal ([`crate::gates::NO_LINE`], one sentence for every cause) changes nothing: no slot, no twin, no
//! personal state, no sidecar. D7: a seated Gate join's body (and the position its `JoinAccept` carries)
//! stands on the arch's buffer cell when a body can stand exactly there; else the ordinary restore or
//! join spawn. Bed spawn, death, inventory and correction debt are restored as for any join.

use super::HostedServer;
use crate::gates::Cell;

impl HostedServer {
    /// D3, D5, D11 — tell joiner `i` of its own rides this tick into a working arch's buffer after a full
    /// run-up (packet 84). A local seat hears nothing here (its own client sees its ride), and neither does any
    /// joiner of a server that honours no line.
    ///
    ///
    /// Tier 3 S12d (spec B §5.3) — a ride into ANY working arch (every working arch has a line) is told too:
    /// the rider already sees the arch and its lamp, so nothing new is revealed, and its own client decides what
    /// the ride means (home when the line names it, on to a contact of its own when its tag matches one).
    /// Fix round 1: the packet carries the lamp and tag judged here, at the ride.
    pub(super) fn send_gate_rides(&mut self, i: usize, rides: &[crate::gates::GateRide]) {
        if i < self.num_local_players || !self.honours_lines() || !rides.iter().any(|r| r.slot == i) {
            return;
        }
        let viewer = self.server.players.get(i).and_then(|sp| sp.verified_pubkey);
        let salt = self.gate_sent[i].salt();
        let mut contacts = None;
        for ride in rides.iter().filter(|r| r.slot == i) {
            if crate::gates::is_working(&self.server.world, ride.keystone)
                && let Some(line) = self.server.world.gates.line_at(ride.keystone)
            {
                // S12d fix round 1 — the line as it stands at the ride, judged against the host's contacts read
                // now: the client dispatches from this snapshot, never from its last packet 83.
                let contacts = contacts.get_or_insert_with(|| self.current_line_contacts());
                let lamp = crate::gates::lamp_for(true, &line, viewer.as_ref(), contacts).to_wire();
                let dest_tag = crate::gates_wire::dest_tag(&salt, &line.destination);
                let (x, y, z) = ride.keystone;
                let packet = crate::gates_wire::GateEnteredPacket { x, y, z, lamp, dest_tag };
                let pkt = crate::protocol::serialize_packet(crate::protocol::PacketType::GateEntered, &packet);
                self.transports[i].send_to_client(&pkt);
            }
        }
    }

    /// S12d fix round 1 — joiner `i`'s connection salt, for tests that check packet 84's tag.
    #[cfg(test)]
    pub(crate) fn gate_salt_for_test(&self, i: usize) -> [u8; 32] {
        self.gate_sent[i].salt()
    }

    /// D6 — the working arch a Gate join by `rider` (its verified persona; `None` a guest) may arrive at.
    /// `None`: refuse with [`crate::gates::NO_LINE`].
    ///
    /// S11b (S12a-04): the line must name the rider on the list the game loop last pushed AND on the host's
    /// files read now (`line_reader`: the book, the Signet blocks and the household's approvals), so an
    /// approval revoked, a row dropped or a block added since the last push refuses the join at once.
    ///
    /// Tier 3 S12d — a rider riding on out of another host's world (`arriving_from` = that host, not the rider
    /// itself): the working arch whose line names THAT host while it is on this host's current line list (the
    /// same predicate, asked of the host it came from). The door has already admitted the rider; a guest never
    /// rides on.
    pub(super) fn gate_line_for(&self, rider: Option<&[u8; 32]>, arriving_from: Option<&[u8; 32]>) -> Option<Cell> {
        let contacts = self.current_line_contacts();
        match (rider, arriving_from) {
            (Some(rider), Some(from)) if from != rider => crate::gates::line_for_rider(&self.server.world, Some(from), &contacts),
            _ => crate::gates::line_for_rider(&self.server.world, rider, &contacts),
        }
    }

    /// D7 — where a seated Gate join stands: the centre of the buffer cell under `keystone`, feet on the
    /// block beneath the track, when a body can stand exactly there (its two cells free, ground under it;
    /// an evicted column reads through, and an owning server loads the columns round it first, as a
    /// restored pose is checked). Rail polish (spec B §5.4): else on ground near the arch
    /// (`gates::arrival_ground`: beside or under the run-up, never in the air over it). `None`: nothing near
    /// the arch will hold a body, or it is not readable, so the ordinary position stands.
    pub(super) fn gate_arrival(&mut self, keystone: Cell) -> Option<glam::Vec3> {
        let (x, y, z) = crate::gates::buffer_of(keystone);
        let at = glam::Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
        let owns = !self.lends_host_world();
        if self.server.can_stand_exactly_loading(at, owns) {
            return Some(at);
        }
        let layout = crate::gates::layout_of(&self.server.world, keystone)?;
        let (world, registry) = (&self.server.world, &self.server.registry);
        crate::gates::arrival_ground(&layout, |at| crate::spawn_safety::can_stand_exactly(world, registry, at))
    }

    /// S12c (spec B §5.4) — a seated Gate join arrives in a cart: a fresh cart on the arch's run-up
    /// [`crate::gates::ARRIVAL_RUN_UP_CELL`] cells out from the buffer, rolling away from the arch at cart
    /// speed, with joiner `i` seated in it (as `run_joiner_mount` seats a joiner, so the body is pinned and
    /// the next StateUpdate's `own_riding` tells its client). Rail polish: it brakes by the lamp
    /// (`gates::arrival_stop_cell`) and holds its rider there until a hop off. The cart goes into whatever
    /// world and ECS the server holds now (a lending host's own, lent for the tick). Returns where the seated
    /// body is; `None` (nothing spawned) when the arch is not laid out, the cell is not track, a cart already
    /// stands there or a body could not stand there, so the caller keeps [`Self::gate_arrival`]'s place.
    pub(super) fn gate_arrival_in_cart(&mut self, i: usize, keystone: Cell) -> Option<glam::Vec3> {
        self.server.players.get(i).filter(|sp| sp.server_simulated && sp.riding.is_none())?;
        let owns = !self.lends_host_world();
        // The stand checks below read blocks only: an owning server loads the columns round the cart's cell
        // first (a `&mut` borrow), as a restored pose is checked.
        let layout = crate::gates::layout_of(&self.server.world, keystone)?;
        let (cell, _) = crate::gates::arrival_cart_cells(&layout)?;
        let _ = self.server.can_stand_exactly_loading(glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5), owns);
        let server = &mut self.server;
        let (world, registry) = (&server.world, &server.registry);
        let mount = crate::gates::spawn_arrival_cart(world, &mut server.ecs, keystone, |at| {
            crate::spawn_safety::can_stand_exactly(world, registry, at)
        })?;
        server.seat(i, mount);
        let sp = &mut server.players[i];
        sp.player.velocity = glam::Vec3::ZERO;
        sp.player.reset_fall();
        Some(sp.player.pos)
    }
}

#[cfg(test)]
thread_local! {
    /// Fix round 1 (test only) — refuse the next join on this thread at the handshake's last refusal check
    /// before `JoinAccept` (where the action session, the gameplay attachment or the personal snapshot can
    /// still refuse it), to prove a refusal there leaves nothing behind.
    pub(crate) static REFUSE_BEFORE_ACCEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the test hook asks for that refusal (taken once).
pub(super) fn refused_before_accept() -> bool {
    #[cfg(test)]
    {
        REFUSE_BEFORE_ACCEPT.with(|r| r.replace(false))
    }
    #[cfg(not(test))]
    {
        false
    }
}

