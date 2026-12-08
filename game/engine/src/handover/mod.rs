//! Explicit checkpoint handover between player-run native hosts.
//!
//! This core supplies bounded encodings, verification, transfer and durable
//! phase boundaries. It has no UI, automatic publication or host-start hook.
//! Prepared records are inert; source retirement precedes committed publication.

pub(crate) mod active_carry;
pub mod certificate;
pub mod checkpoint;
pub(crate) mod codec;
pub mod context;
pub mod crypto;
pub mod durable;
pub mod ledger;
pub(crate) mod live;
pub mod manifest;
pub mod personal;
pub mod phase;
pub mod rename;
pub mod stored;
#[cfg(test)]
pub(crate) mod relay_fixture;
pub mod stream;

pub const PLAINTEXT_LIMIT: usize = 16_384;
pub const CIPHERTEXT_LIMIT: usize = 21_936;
pub const EVENT_LIMIT: usize = 24 * 1024;
pub const RELAY_FRAME_LIMIT: usize = 32 * 1024;
pub const PROOF_LIMIT: usize = 4096;
pub const STORED_KIND: u16 = 1099;

/// S17 (B27): the recipient a stored certificate's outer tags name. A certificate sealed since S17 carries the
/// recipient's `p` and then a NIP-40 `expiration` at the root's expiry (`expiry`), so a relay may drop it once
/// the handover can no longer complete; one sealed before S17 carries the `p` alone and is still read. Any
/// other shape, or an expiration that is not exactly the root's, names no recipient.
pub(crate) fn stored_recipient_tag(ev: &nostr::Event, expiry: u64) -> Option<String> {
    let tags: Vec<_> = ev.tags.iter().map(|t| t.as_slice()).collect();
    let (p, rest) = tags.split_first()?;
    let expiry = expiry.to_string();
    let rest_ok = match rest {
        [] => true,
        [e] => e.len() == 2 && e[0] == "expiration" && e[1] == expiry,
        _ => false,
    };
    (rest_ok && p.len() == 2 && p[0] == "p").then(|| p[1].clone())
}
pub type Hash = [u8; 32];
pub type Id = [u8; 16];
pub type Result<T> = std::result::Result<T, Error>;

/// Deliberately does not carry keys, bearers, ciphertext or untrusted frame text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Invalid(&'static str),
    Limit(&'static str),
    State(&'static str),
    Io,
    UncertainDurability,
    Cancelled,
    Deadline,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "handover: {self:?}")
    }
}
impl std::error::Error for Error {}

pub fn hash(bytes: &[u8]) -> Hash {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}
