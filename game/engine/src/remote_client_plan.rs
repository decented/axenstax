//! Tier 3 S6b-1 (B5) — the connection's side of a Plan read (`plan_copy_client`): open one, and the frame's
//! check that drops it. Native only.

use super::*;

/// The next connection number (fix round, B4-B9 review).
pub(super) fn next_connection_serial() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl RemoteClient {
    /// [`Self::open_plan_read_in`] outside any window opening. Tests only.
    #[cfg(test)]
    pub(crate) fn open_plan_read_at(&mut self, cell: [i32; 3], generation: u64) -> bool {
        self.open_plan_read_in(cell, generation, 0)
    }

    /// Open a read of the plaque at `cell` (any earlier read goes) under the sign-in generation `generation` (read
    /// by the caller), in the plaque window's opening `opening` (`PlayerSlot::plaque_opening`). `false`, and nothing
    /// sent, unless joined and neither parked nor draining for a handover.
    pub(crate) fn open_plan_read_in(&mut self, cell: [i32; 3], generation: u64, opening: u64) -> bool {
        if !self.plan_read_live() {
            return false;
        }
        let req = self.plan_read.open_in(cell, self.tick, generation, opening);
        self.send_plan_cancels();
        self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &req));
        true
    }

    /// Each frame, with the plaque the seat's window is open at: the read (or its verified body) is dropped if
    /// the window is shut or elsewhere, the sign-in changed, the connection ended, or the link is draining or
    /// parked for a handover; an open read past its time stops.
    pub fn plan_read_frame(&mut self, window: Option<[i32; 3]>) {
        self.plan_read_frame_at(window, crate::signet::native_signer::generation());
    }

    /// [`Self::plan_read_frame`] with the sign-in generation `generation` now (read by the caller).
    pub(crate) fn plan_read_frame_at(&mut self, window: Option<[i32; 3]>, generation: u64) {
        let window = if self.plan_read_live() { window } else { None };
        self.plan_read.frame(self.tick, window, generation);
        self.send_plan_cancels();
    }

    /// Tell the host of every read this client stopped itself (fix round 2): it stops sending them. Dropped
    /// unsent when the link is not live (a new connection starts afresh).
    fn send_plan_cancels(&mut self) {
        let live = self.plan_read_live();
        for seq in self.plan_read.take_cancels() {
            if live {
                let cancel = crate::plan_body_wire::PlanBodyCancel { seq };
                self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &cancel));
            }
        }
    }

    fn plan_read_live(&self) -> bool {
        self.is_connected() && !self.parked && self.handover_drain.is_none()
    }

    /// This connection's number in this process (fix round, B4-B9 review): a copy record names it.
    pub fn connection_serial(&self) -> u64 {
        self.connection_serial
    }

    /// This connection's read.
    pub fn plan_read(&self) -> &crate::plan_copy_client::PlanReadClient {
        &self.plan_read
    }

    /// This connection's read, for the take (B6).
    pub fn plan_read_mut(&mut self) -> &mut crate::plan_copy_client::PlanReadClient {
        &mut self.plan_read
    }
}
