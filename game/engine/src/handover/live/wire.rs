//! Control frames between a source host and ONE selected joiner, carried as
//! `PacketType::Handover` payloads over their existing authenticated direct
//! connection (never a relay). Bounded: every frame is at most the ordinary
//! packet payload and decodes with a hard limit and no trailing bytes.
use crate::handover::{Error, Id, Result};
use serde::{Deserialize, Serialize};

pub const FRAME_LIMIT: u64 = crate::protocol::MAX_PACKET_SIZE;
/// Manifest parts and archive chunks share the core's 16KiB chunk size.
pub const PART_LIMIT: usize = crate::handover::stream::CHUNK_LIMIT;
pub const TEXT_LIMIT: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    /// Source → recipient: what is offered, and the source's fresh challenge
    /// that the recipient's Ready must sign. The root fields let the
    /// recipient rebuild the invitation context it already holds.
    Propose {
        transfer: Id,
        world_name: String,
        source_npub: String,
        challenge: Id,
        root_runtime: [u8; 32],
        root_persona: String,
        root_expiry: u64,
        root_relays: Vec<String>,
        lineage: Id,
    },
    /// Recipient → source: explicit consent, proven by the recipient's
    /// runtime key (fresh signature over the proposal) and its persona's
    /// player attestation; plus the recipient's own fresh challenge that the
    /// source's checkpoint offer must sign.
    Accept {
        transfer: Id,
        runtime: [u8; 32],
        attestation: String,
        acceptance: String,
        challenge: Id,
    },
    /// Recipient → source: no, with the typed reason the source shows.
    Decline { transfer: Id, reason: DeclineReason },
    ManifestPart { transfer: Id, total: u32, offset: u32, bytes: Vec<u8> },
    /// The signed checkpoint offer plus the source's own runtime-signed
    /// agreement (`source_agreement_content`), whose hash the manifest binds.
    Offer { transfer: Id, core: Vec<u8>, offer: String, agreement: String },
    Chunk { transfer: Id, offset: u64, bytes: Vec<u8> },
    Ack { transfer: Id, through: u64 },
    Ready { transfer: Id, event: String },
    /// CP13b (D2): after the bearer was disclosed the source's Abort
    /// carries its signed Aborted (`aborted`), which a recipient past its ack
    /// verifies exactly as it verifies the published one; before that, None.
    Abort { transfer: Id, aborted: Option<String> },
    /// Source → every joined player: play is paused for a handover (or
    /// resumes). Joiners stop sending input while paused.
    Notice { transfer: Id, paused: bool },
    /// Source → recipient, after its Ready verified and immediately before
    /// Prepared is published (P2): the live invitation's bearer, the point
    /// of no return for it. Inside the authenticated, encrypted direct
    /// session only; Prepared is sealed to the key derived from it.
    Bearer {
        transfer: Id,
        #[serde(with = "bearer_field")]
        bearer: super::bearer::Bearer,
    },
    /// Source → recipient: the exact Prepared event the source published
    /// and read back.
    Prepared { transfer: Id, event: String },
    /// Recipient → source, after Prepared is durable here (M-2): its runtime
    /// signs `prepared_ack_content`, binding the transfer, the Prepared
    /// event hash and `prepared_ack_proof` (only a bearer holder computes it).
    PreparedAck { transfer: Id, event: String },
    /// Source's ordered stop after its last ordinary output. APPEND-ONLY.
    FreezeFence { fence: super::park::Fence },
    /// Actual parked recipient's fixed runtime signature; not a Personal ACK.
    Parked { proof: super::park::Proof },
}

/// Why a recipient declined a proposal. Every decline is typed: the source
/// shows the reason (`copy::host_declined`), never a silent "no".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeclineReason {
    /// The player chose Decline (or left the world before answering).
    Player,
    /// The recipient is already in another handover.
    Busy,
    /// The recipient's join verified no host (a LAN join): it can't check
    /// that the proposal comes from the invitation's host.
    UnverifiedHost,
    /// The recipient isn't signed in for online play on this machine.
    NotReady,
    /// The proposal didn't match the host the recipient verified.
    Invalid,
}


impl Frame {
    pub fn transfer(&self) -> Id {
        match self {
            Frame::Propose { transfer, .. }
            | Frame::Accept { transfer, .. }
            | Frame::Decline { transfer, .. }
            | Frame::ManifestPart { transfer, .. }
            | Frame::Offer { transfer, .. }
            | Frame::Chunk { transfer, .. }
            | Frame::Ack { transfer, .. }
            | Frame::Ready { transfer, .. }
            | Frame::Abort { transfer, .. }
            | Frame::Notice { transfer, .. }
            | Frame::Bearer { transfer, .. }
            | Frame::Prepared { transfer, .. }
            | Frame::PreparedAck { transfer, .. } => *transfer,
            Frame::FreezeFence { fence } => fence.transfer,
            Frame::Parked { proof } => proof.transfer,
        }
    }
    fn validate(&self) -> Result<()> {
        let long = |s: &String| s.len() > TEXT_LIMIT;
        let bad = match self {
            Frame::Propose { world_name, source_npub, root_persona, root_relays, .. } => {
                world_name.len() > 128 || long(source_npub) || long(root_persona) || root_relays.len() > 8 || root_relays.iter().any(long)
            }
            Frame::Accept { attestation, acceptance, .. } => long(attestation) || long(acceptance),
            Frame::ManifestPart { bytes, .. } | Frame::Chunk { bytes, .. } => bytes.len() > PART_LIMIT,
            Frame::Offer { core, offer, agreement, .. } => {
                core.len() > crate::handover::certificate::CORE_LIMIT || long(offer) || long(agreement)
            }
            Frame::Ready { event, .. } | Frame::PreparedAck { event, .. } => long(event),
            Frame::Prepared { event, .. } => event.len() > crate::handover::EVENT_LIMIT,
            Frame::Abort { aborted: Some(event), .. } => event.len() > crate::handover::EVENT_LIMIT,
            _ => false,
        };
        if bad {
            return Err(Error::Limit("handover frame field"));
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        // S11b G3b (H3) — `bincode::serialize`'s layout (fixint), at most `FRAME_LIMIT` bytes, as before.
        let bytes = bincode::serialize(self).map_err(|_| Error::Limit("handover frame"))?;
        if bytes.len() as u64 > FRAME_LIMIT {
            return Err(Error::Limit("handover frame"));
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if Self::is_fixed_park_control(bytes) && bytes.len() + 1 > super::park::WIRE_CAP {
            return Err(Error::Limit("handover park control"));
        }
        // S11b G3b (H3) — the limit really kept (`bounded::decode`).
        let f: Frame = crate::bounded::decode(bytes, FRAME_LIMIT, crate::bounded::Trailing::Reject)
            .map_err(|_| Error::Invalid("handover frame"))?;
        f.validate()?;
        Ok(f)
    }

    /// The fixed-int bincode discriminant, pinned by the new codec controls.
    pub(crate) fn is_freeze_fence(bytes: &[u8]) -> bool {
        bytes.starts_with(&13u32.to_le_bytes())
    }

    pub(crate) fn is_fixed_park_control(bytes: &[u8]) -> bool {
        Self::is_freeze_fence(bytes) || bytes.starts_with(&14u32.to_le_bytes())
    }
}

/// The recipient's acceptance, signed by its runtime key: domain, transfer,
/// the source's challenge, the world name and the source npub it saw.
pub fn acceptance_content(transfer: Id, challenge: Id, world_name: &str, source_npub: &str) -> String {
    use base64::Engine;
    let mut v = Vec::new();
    crate::handover::codec::frame(&mut v, b"AxeNStax/handover/accept/v1");
    v.extend_from_slice(&transfer);
    v.extend_from_slice(&challenge);
    crate::handover::codec::frame(&mut v, world_name.as_bytes());
    crate::handover::codec::frame(&mut v, source_npub.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(v)
}

/// The source's own agreement, signed by its runtime key (the key the
/// certificate names as source runtime): a distinct domain from the
/// recipient's acceptance, binding transfer, the source's challenge, the
/// world name and the recipient npub it is handing to.
pub fn source_agreement_content(transfer: Id, challenge: Id, world_name: &str, recipient_npub: &str) -> String {
    use base64::Engine;
    let mut v = Vec::new();
    crate::handover::codec::frame(&mut v, b"AxeNStax/handover/source-agree/v1");
    v.extend_from_slice(&transfer);
    v.extend_from_slice(&challenge);
    crate::handover::codec::frame(&mut v, world_name.as_bytes());
    crate::handover::codec::frame(&mut v, recipient_npub.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(v)
}

/// The recipient's Prepared acknowledgement (M-2), signed by its runtime
/// key: the transfer, the exact Prepared event hash it persisted, and the
/// bearer possession proof (`prepared_ack_proof`).
pub fn prepared_ack_content(transfer: Id, prepared: crate::handover::Hash, proof: crate::handover::Hash) -> String {
    use base64::Engine;
    let mut v = Vec::new();
    crate::handover::codec::frame(&mut v, b"AxeNStax/handover/prepared-ack/v2");
    v.extend_from_slice(&transfer);
    v.extend_from_slice(&prepared);
    v.extend_from_slice(&proof);
    base64::engine::general_purpose::STANDARD.encode(v)
}

/// CP7 review LOW-2: a real possession proof of the disclosed bearer,
/// HKDF(bearer, C, "prepared-ack", Prepared hash). The root capability is
/// not one (it is computable from Prepared's public `p` tag and C); this is,
/// because only a holder of the bearer can compute it.
pub fn prepared_ack_proof(root: &crate::handover::context::RootContext, bearer: &Id, prepared: crate::handover::Hash) -> crate::handover::Hash {
    use nostr::hashes::Hash as _;
    let mut salt = Vec::new();
    crate::handover::codec::frame(&mut salt, b"AxeNStax/handover/prepared-ack-proof/v1");
    salt.extend_from_slice(&root.digest());
    let prk = nostr::util::hkdf::extract(&salt, bearer);
    let mut info = Vec::new();
    crate::handover::codec::frame(&mut info, b"prepared-ack");
    info.extend_from_slice(&prepared);
    let okm = nostr::util::hkdf::expand(prk.as_byte_array(), &info, 32);
    let mut out = [0; 32];
    out.copy_from_slice(&okm);
    out
}

/// The lineage of a root invitation: derived from its context digest, so
/// the recipient recomputes it from the host it verified instead of
/// trusting a value the source sent. A new invitation is a new lineage.
pub fn root_lineage(root: &crate::handover::context::RootContext) -> Id {
    let mut v = b"AxeNStax/handover/lineage/v1".to_vec();
    v.extend_from_slice(&root.digest());
    let h = crate::handover::hash(&v);
    let mut id = [0; 16];
    id.copy_from_slice(&h[..16]);
    id
}

/// CP8 review LOW-4: the one place a `Bearer` is (de)serialised, the field of
/// `Frame::Bearer` (same bytes as the derive it replaces: a newtype over
/// the 16 bytes).
mod bearer_field {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub(super) fn serialize<S: Serializer>(b: &super::super::bearer::Bearer, s: S) -> Result<S::Ok, S::Error> {
        b.expose().serialize(s)
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<super::super::bearer::Bearer, D::Error> {
        let mut bytes = <crate::handover::Id>::deserialize(d)?;
        let b = super::super::bearer::Bearer::new(bytes);
        zeroize::Zeroize::zeroize(&mut bytes);
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn propose(relay_len: usize) -> Frame {
        Frame::Propose {
            transfer: [1; 16],
            world_name: "w".into(),
            source_npub: "n".into(),
            challenge: [2; 16],
            root_runtime: [3; 32],
            root_persona: "p".into(),
            root_expiry: 9,
            root_relays: vec!["r".repeat(relay_len); 8],
            lineage: [4; 16],
        }
    }

    /// S11b G3b (H3) — a frame past `FRAME_LIMIT` whose every field is within its own bound (eight relays of
    /// 8 KiB) is refused at decode, before validation: the limit is kept (bincode 1.3's slice decode dropped
    /// it). Within the limit it round-trips, and `encode` writes `bincode::serialize`'s bytes.
    #[test]
    fn a_frame_past_the_frame_limit_is_refused_at_decode() {
        let past = propose(TEXT_LIMIT);
        let bytes = bincode::serialize(&past).unwrap();
        assert!(bytes.len() as u64 > FRAME_LIMIT, "the frame is past the limit");
        assert!(past.validate().is_ok(), "every field within its own bound");
        assert!(Frame::decode(&bytes).is_err(), "refused at decode");
        assert!(past.encode().is_err(), "and never sent");
        let within = propose(16);
        let encoded = within.encode().unwrap();
        assert_eq!(encoded, bincode::serialize(&within).unwrap(), "the layout is bincode's");
        assert_eq!(Frame::decode(&encoded).unwrap(), within, "round trip");
        let mut trailing = encoded;
        trailing.push(0);
        assert!(Frame::decode(&trailing).is_err(), "trailing bytes refused, as before");
    }
}
