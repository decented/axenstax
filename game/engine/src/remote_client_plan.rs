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
        self.open_plan_read_in(cell, None, generation, 0)
    }

    /// Open a read of the plaque at `cell`, or of the drawing `shelf` in the Library whose Work Plaque is there (any earlier
    /// read goes) under the sign-in generation `generation` (read
    /// by the caller), in the plaque window's opening `opening` (`PlayerSlot::plaque_opening`). `false`, and nothing
    /// sent, unless joined and neither parked nor draining for a handover.
    pub(crate) fn open_plan_read_in(&mut self, cell: [i32; 3], shelf: Option<[u8; 32]>, generation: u64, opening: u64) -> bool {
        if !self.plan_read_live() {
            return false;
        }
        let req = self.plan_read.open_in(cell, shelf, self.tick, generation, opening);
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

    /// Tier 3 S6b-2 — start an upload of `blob` (the deflated `Incoming` in file form) for `purpose`, under the
    /// sign-in generation `generation`: its head goes now. `None`, and nothing sent, unless joined and neither
    /// parked nor draining for a handover, or when the body is outside the wire's bounds.
    pub(crate) fn open_plan_upload(
        &mut self,
        purpose: crate::plan_upload_wire::UploadPurpose,
        blob: Vec<u8>,
        form_marker: [u8; 32],
        generation: u64,
    ) -> Option<u32> {
        if !self.plan_read_live() {
            return None;
        }
        let head = self.plan_upload.start(purpose, blob, form_marker, self.tick, generation)?;
        self.send_plan_upload_cancels();
        let up = crate::plan_upload_wire::PlanUploadUp::Head(head);
        self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanUpload, &up));
        Some(head.seq)
    }

    /// S6b-2 fix F1 — hold a joined capture's file-form upload (`blob`, `form_marker`) for the mint `mint_seq`
    /// (the `PlanMinted` request's seq): it goes from [`Self::plan_upload_frame`] once that request has left.
    pub(crate) fn queue_capture_upload(&mut self, mint_seq: u32, blob: Vec<u8>, form_marker: [u8; 32], generation: u64) {
        self.plan_upload.queue_capture(mint_seq, blob, form_marker, self.tick, generation);
    }

    /// Each frame: the upload's chunks under the host's credit, or its cancel (generation changed, link not live,
    /// deadline).
    pub fn plan_upload_frame(&mut self) {
        self.plan_upload_frame_at(crate::signet::native_signer::generation());
    }

    /// [`Self::plan_upload_frame`] with the sign-in generation `generation` now (read by the caller).
    pub(crate) fn plan_upload_frame_at(&mut self, generation: u64) {
        let live = self.plan_read_live();
        // S6b-2 fix F1 — a joined capture's upload goes once its `PlanMinted` has left (it parks the host's
        // pending capture, which the head needs) and no other upload is live.
        if live {
            let queued = &self.queued_requests;
            let due = self.plan_upload.due_capture(self.tick, generation, |mint| queued.iter().any(|(_, r)| r.seq() == Some(mint)));
            if let Some((purpose, blob, form)) = due {
                let _ = self.open_plan_upload(purpose, blob, form, generation);
            }
        }
        for up in self.plan_upload.frame(self.tick, generation, live) {
            self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanUpload, &up));
        }
        self.send_plan_upload_cancels();
    }

    /// End this connection's upload (the panel closed, a handover drain); its cancel goes now if the link is live.
    #[allow(dead_code)] // BRIDGE: Tier 3 S6b-2 Agent 3 — the panel calls it; remove when it lands.
    pub(crate) fn cancel_plan_upload(&mut self) {
        self.plan_upload.cancel();
        self.send_plan_upload_cancels();
    }

    /// The maker's signature over the challenge upload `seq` was asked: sent now if the link is live.
    pub(crate) fn prove_drawing(&mut self, seq: u32, sig: [u8; 64]) {
        if self.plan_read_live() {
            let up = crate::plan_upload_wire::PlanUploadUp::Prove { seq, sig };
            self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanUpload, &up));
        }
    }

    fn send_plan_upload_cancels(&mut self) {
        let live = self.plan_read_live();
        for seq in self.plan_upload.take_cancels() {
            if live {
                let up = crate::plan_upload_wire::PlanUploadUp::Cancel { seq };
                self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanUpload, &up));
            }
        }
    }

    /// This connection's upload (the panel reads its answers).
    #[allow(dead_code)] // BRIDGE: Tier 3 S6b-2 Agent 3 — the panel calls it; remove when it lands.
    pub(crate) fn plan_upload_mut(&mut self) -> &mut crate::plan_upload_client::PlanUploadClient {
        &mut self.plan_upload
    }
}
