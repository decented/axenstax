//! Tier 3 S11 (decisions 3, 5, 7, 13; round 3 T1, T2, T7, T8) — the maker's mark.
//!
//! A Plan captured on a native build gets a fresh secp256k1 key pair of its own. Its **mark key** (the x-only
//! public half, [`MarkKey`]) rides the Plan item and the plaque row (`PlanData::mark`, `ArchitectPlaqueData::mark`);
//! its **mark** ([`Mark`]) is a BIP-340 signature by that key over [`mark_message`], the design hash under the
//! domain `AxeNStax/plan-mark/v1`. The secret half is kept only for a signed-in persona, in
//! `profile/personas/<npub>/plan_marks.json` ([`MarkSecrets`]); a signed-out capture gets a mark whose secret is
//! never written ([`mark_plan`]), so only a persona can later show a mark is theirs.
//!
//! A mark is shown as two words ([`two_words`]), never as hex. "Show this is mine" signs [`claim_message`]
//! (its own domain, `AxeNStax/plan-claim/v1`), so a mark signature never passes as a claim, nor a claim as a mark.
//! A Library's shelf asks for [`shelf_message`] under a third domain of its own, for the same reason.
//!
//! The types and the two words compile on every target, so a web build decodes a Plan that carries a mark key.
//! The two messages (with their domains), signing, verifying, key generation and the secrets file are native only
//! (H4: the domains are forbidden markers of the web bundle, `tools/smoke/forbidden-symbol.mjs`) (T8: the web makes
//! and verifies no marks). Nothing here is on an authority tick: key generation and the file belong to the
//! capturing client.


use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use sha2::{Digest, Sha256};

/// The domain of the mark's signed message (B §3.2).
#[cfg(not(target_arch = "wasm32"))]
pub const MARK_DOMAIN: &[u8] = b"AxeNStax/plan-mark/v1";
/// The domain of a claim's signed message (decision 7).
#[cfg(not(target_arch = "wasm32"))] // the web signs no claims (decision 13)
pub const CLAIM_DOMAIN: &[u8] = b"AxeNStax/plan-claim/v1";

/// Tier 3 S14 (review blocker) — the domain of a name proof: the mark's secret saying which persona made it.
#[cfg(not(target_arch = "wasm32"))]
pub const NAME_DOMAIN: &[u8] = b"AxeNStax/plan-name/v1";

/// Tier 3 S14 — `SHA-256("AxeNStax/plan-name/v1" || mark key || design hash || persona key)`: what the mark's
/// secret signs to say `persona` made this design under this mark. Every field is 32 bytes.
#[cfg(not(target_arch = "wasm32"))]
pub fn name_message(mark: &MarkKey, design_hash: &[u8; 32], persona: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(NAME_DOMAIN);
    h.update(mark.0);
    h.update(design_hash);
    h.update(persona);
    h.finalize().into()
}

/// The domain of a Library shelf's signed message (Spec W §3.7a): leaving a drawing or taking one down.
#[cfg(not(target_arch = "wasm32"))]
pub const SHELF_DOMAIN: &[u8] = b"AxeNStax/plan-shelf/v1";

/// What a Library shelf asks a mark's secret to say. The two are different messages, so permission to leave a
/// drawing never takes one down, nor the reverse.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShelfAct {
    Leave = 1,
    TakeDown = 2,
}

/// Everything a shelf's proof binds, as the authority recorded it when it asked. Packet 86 carries it to a joined maker
/// (`PlanUploadDown::Challenge`); the maker sends back its signature alone.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShelfProof {
    pub act: ShelfAct,
    pub nonce: [u8; 32],
    pub mark: MarkKey,
    pub design_hash: [u8; 32],
    pub world_session: [u8; 32],
    pub place: crate::places::state::PlaceKey,
    /// A later Place at the same key is another Place.
    pub incarnation: u32,
    /// The asking persona's x-only key.
    pub persona: [u8; 32],
}

/// `SHA-256("AxeNStax/plan-shelf/v1" || act || nonce || mark key || design hash || world session id || Place
/// cx || cz || incarnation || persona key)`. The act is one byte, the Place's three numbers are four
/// little-endian bytes each and every other field is 32 bytes, so no two different requests share a message.
#[cfg(not(target_arch = "wasm32"))]
pub fn shelf_message(p: &ShelfProof) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(SHELF_DOMAIN);
    h.update([p.act as u8]);
    h.update(p.nonce);
    h.update(p.mark.0);
    h.update(p.design_hash);
    h.update(p.world_session);
    h.update(p.place.cx.to_le_bytes());
    h.update(p.place.cz.to_le_bytes());
    h.update(p.incarnation.to_le_bytes());
    h.update(p.persona);
    h.finalize().into()
}

/// A Plan's mark key: the x-only public key of the pair made for that one Plan. Never shown as hex; see
/// [`two_words`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MarkKey(pub [u8; 32]);

/// A mark: the key and its BIP-340 signature over [`mark_message`] of the design hash it was made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub key: MarkKey,
    #[serde(with = "sig64")]
    pub sig: [u8; 64],
}

/// `SHA-256("AxeNStax/plan-mark/v1" || design hash)`: what a mark signs.
#[cfg(not(target_arch = "wasm32"))]
pub fn mark_message(design_hash: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(MARK_DOMAIN);
    h.update(design_hash);
    h.finalize().into()
}

/// Decision 7 — `SHA-256("AxeNStax/plan-claim/v1" || nonce || mark key || design hash || world session id ||
/// claimant key)`: what "Show this is mine" signs with the mark's secret. Every field is 32 bytes, so no two
/// different claims share a message. The nonce is the host's, fresh per request; the world session id names
/// the world session the claim is for; the claimant key is the claiming persona's x-only key.
#[cfg(not(target_arch = "wasm32"))] // the web signs no claims (decision 13)
pub fn claim_message(
    nonce: &[u8; 32],
    mark: &MarkKey,
    design_hash: &[u8; 32],
    world_session: &[u8; 32],
    claimant: &[u8; 32],
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(CLAIM_DOMAIN);
    h.update(nonce);
    h.update(mark.0);
    h.update(design_hash);
    h.update(world_session);
    h.update(claimant);
    h.finalize().into()
}

/// The two words a mark shows as (B §3.2): the Feast lists, indexed by the mark key's first two bytes. The only
/// text form of a mark on any surface.
pub fn two_words(key: &MarkKey) -> String {
    crate::feast::two_words(key.0[0], key.0[1])
}

/// Serde for a 64-byte signature: a fixed tuple of 64 bytes (bincode: the raw bytes, no length).
pub(crate) mod sig64 {
    use serde::de::{Error, SeqAccess, Visitor};
    use serde::ser::SerializeTuple;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(sig: &[u8; 64], s: S) -> Result<S::Ok, S::Error> {
        let mut t = s.serialize_tuple(64)?;
        for b in sig {
            t.serialize_element(b)?;
        }
        t.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 64], D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = [u8; 64];
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("64 signature bytes")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<[u8; 64], A::Error> {
                let mut out = [0u8; 64];
                for (i, b) in out.iter_mut().enumerate() {
                    *b = seq.next_element()?.ok_or_else(|| A::Error::invalid_length(i, &self))?;
                }
                Ok(out)
            }
        }
        d.deserialize_tuple(64, V)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{claim_message, mark_message, name_message, shelf_message, Mark, MarkKey, ShelfProof};
    use crate::persona_store::Owner;
    use crate::plan::PlanData;
    use secp256k1::{Keypair, Message, Secp256k1};
    use serde::{Deserialize, Serialize};
    use std::path::{Path, PathBuf};

    /// The secrets file's name in a persona's folder.
    pub const SECRETS_FILE: &str = "plan_marks.json";
    /// At most this many secrets are kept; the oldest go first (decision 5).
    pub const MAX_SECRET_ROWS: usize = 8_192;
    /// The secrets file is read only up to this size, before any parsing (decision 5, R14).
    pub const MAX_SECRETS_BYTES: u64 = 2 * 1024 * 1024;
    const SECRETS_VERSION: u8 = 1;

    /// Why no mark could be made.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum MarkError {
        /// The system's random source failed.
        Random,
    }

    /// A mark's secret half. Never printed.
    #[derive(Clone, PartialEq, Eq)]
    pub struct MarkSecret([u8; 32]);

    impl std::fmt::Debug for MarkSecret {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("MarkSecret(..)")
        }
    }

    impl MarkSecret {
        fn keypair(&self) -> Option<Keypair> {
            Keypair::from_seckey_slice(&Secp256k1::signing_only(), &self.0).ok()
        }

        /// The mark key this secret signs for (`None` if the bytes are no valid secret).
        pub fn key(&self) -> Option<MarkKey> {
            self.keypair().map(|kp| MarkKey(kp.x_only_public_key().0.serialize()))
        }

        /// BIP-340 over `msg` with fresh auxiliary randomness.
        fn sign(&self, msg: &[u8; 32]) -> Result<[u8; 64], MarkError> {
            let kp = self.keypair().ok_or(MarkError::Random)?;
            let mut aux = [0u8; 32];
            getrandom::fill(&mut aux).map_err(|_| MarkError::Random)?;
            let secp = Secp256k1::signing_only();
            Ok(secp.sign_schnorr_with_aux_rand(&Message::from_digest(*msg), &kp, &aux).serialize())
        }

        #[cfg(test)]
        pub(crate) fn from_bytes(b: [u8; 32]) -> Self {
            MarkSecret(b)
        }

        #[cfg(test)]
        pub(crate) fn bytes(&self) -> [u8; 32] {
            self.0
        }
    }

    /// A fresh key pair for one Plan.
    pub fn fresh_secret() -> Result<MarkSecret, MarkError> {
        for _ in 0..16 {
            let mut b = [0u8; 32];
            getrandom::fill(&mut b).map_err(|_| MarkError::Random)?;
            let s = MarkSecret(b);
            if s.key().is_some() {
                return Ok(s);
            }
        }
        Err(MarkError::Random)
    }

    /// The mark `secret` makes for `design_hash`.
    pub fn sign_mark(secret: &MarkSecret, design_hash: &[u8; 32]) -> Result<Mark, MarkError> {
        let key = secret.key().ok_or(MarkError::Random)?;
        Ok(Mark { key, sig: secret.sign(&mark_message(design_hash))? })
    }

    /// Is `mark` a signature by its own key over `design_hash`?
    pub fn verify_mark(mark: &Mark, design_hash: &[u8; 32]) -> bool {
        crate::signet::verify::schnorr_verify_bip340(&mark.key.0, &mark_message(design_hash), &mark.sig)
    }

    /// Decision 7 — sign a claim ([`claim_message`]) with the secret of the mark shown.
    pub fn sign_claim(
        secret: &MarkSecret,
        nonce: &[u8; 32],
        design_hash: &[u8; 32],
        world_session: &[u8; 32],
        claimant: &[u8; 32],
    ) -> Result<[u8; 64], MarkError> {
        let key = secret.key().ok_or(MarkError::Random)?;
        secret.sign(&claim_message(nonce, &key, design_hash, world_session, claimant))
    }

    /// Decision 7 — does `sig` prove the holder of `mark`'s secret signed this claim?
    pub fn verify_claim(
        mark: &MarkKey,
        nonce: &[u8; 32],
        design_hash: &[u8; 32],
        world_session: &[u8; 32],
        claimant: &[u8; 32],
        sig: &[u8; 64],
    ) -> bool {
        let msg = claim_message(nonce, mark, design_hash, world_session, claimant);
        crate::signet::verify::schnorr_verify_bip340(&mark.0, &msg, sig)
    }

    /// Tier 3 S14 — the name proof ([`name_message`]) signed with the secret of the mark.
    pub fn sign_name(secret: &MarkSecret, design_hash: &[u8; 32], persona: &[u8; 32]) -> Result<[u8; 64], MarkError> {
        let key = secret.key().ok_or(MarkError::Random)?;
        secret.sign(&name_message(&key, design_hash, persona))
    }

    /// Tier 3 S14 — does `sig` prove the holder of `mark`'s secret said `persona` made this design?
    pub fn verify_name(mark: &MarkKey, design_hash: &[u8; 32], persona: &[u8; 32], sig: &[u8; 64]) -> bool {
        crate::signet::verify::schnorr_verify_bip340(&mark.0, &name_message(mark, design_hash, persona), sig)
    }

    /// Sign a Library shelf's request ([`shelf_message`]) with the secret of the mark it names. Refused for any
    /// other mark's secret.
    pub fn sign_shelf(secret: &MarkSecret, p: &ShelfProof) -> Result<[u8; 64], MarkError> {
        if secret.key() != Some(p.mark) {
            return Err(MarkError::Random);
        }
        secret.sign(&shelf_message(p))
    }

    /// Does `sig` prove the holder of the mark's secret agreed to exactly this request?
    pub fn verify_shelf(p: &ShelfProof, sig: &[u8; 64]) -> bool {
        crate::signet::verify::schnorr_verify_bip340(&p.mark.0, &shelf_message(p), sig)
    }

    /// `profile/personas/<npub hex>/plan_marks.json` under `root`.
    pub fn secrets_path(root: &Path, persona: &[u8; 32]) -> PathBuf {
        crate::persona_store::persona_dir(root, persona).join(SECRETS_FILE)
    }

    /// What [`mark_plan`] made.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Minted {
        pub mark: Mark,
        /// The secret was written to the persona's secrets file. `false` signed out (never written), or when the
        /// write failed (the mark still travels; it cannot be claimed).
        pub kept: bool,
    }

    /// Decision 5 — give `plan` a fresh mark, captured by a seat whose stores are `owner` under `root`: a new key
    /// pair, the key set on the Plan ([`PlanData::set_mark`], which lifts its version), and the signature over
    /// the design hash computed after that. A signed-in persona keeps the secret; a signed-out seat (and a
    /// process with no interactive sign-in) gets the mark and nothing is written anywhere. On an error the Plan
    /// is left as it was.
    pub fn mark_plan(plan: &mut PlanData, root: &Path, owner: Owner) -> Result<Minted, MarkError> {
        let secret = fresh_secret()?;
        let key = secret.key().ok_or(MarkError::Random)?;
        let mut marked = plan.clone();
        marked.set_mark(key);
        let mark = sign_mark(&secret, &crate::plan_wash::design_hash(&marked))?;
        *plan = marked;
        let kept = match owner {
            Owner::Persona(persona) => keep(&secrets_path(root, &persona), key, secret),
            Owner::SignedOut | Owner::Install => false,
        };
        Ok(Minted { mark, kept })
    }

    fn keep(path: &Path, key: MarkKey, secret: MarkSecret) -> bool {
        // S11b, S11-09 — held across the reread, the insert and the replace: another copy of the game keeping a
        // secret in this file at the same time waits, and neither secret is lost.
        let _held = match crate::save::lock_beside(path) {
            Ok(held) => held,
            Err(e) => {
                log::warn!("plan marks: {} could not be locked ({e}); the new mark's secret was not kept", path.display());
                return false;
            },
        };
        // A file that is there but cannot be read now, or is not one this build understands (bad JSON, another
        // version, past its bound), is left as it is: writing over it would erase every secret it holds, so
        // this mark goes unkept instead (the capture still works; its mark just cannot be claimed later).
        let mut secrets = match MarkSecrets::read(path) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("plan marks: {} could not be read ({e}); the new mark's secret was not kept", path.display());
                return false;
            },
        };
        secrets.insert(key, secret);
        match secrets.save(path) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("plan marks: the secret for a new mark was not kept: {e}");
                false
            },
        }
    }

    #[derive(Serialize, Deserialize)]
    struct SecretsFile {
        version: u8,
        rows: Vec<SecretRow>,
    }

    #[derive(Serialize, Deserialize)]
    struct SecretRow {
        mark: String,
        secret: String,
    }

    /// Decision 5 — one persona's mark secrets, oldest first, at most [`MAX_SECRET_ROWS`].
    #[derive(Debug, Default)]
    pub struct MarkSecrets {
        rows: Vec<(MarkKey, MarkSecret)>,
    }

    fn hex32(s: &str) -> Option<[u8; 32]> {
        let v = hex::decode(s).ok()?;
        v.try_into().ok()
    }

    impl MarkSecrets {
        /// Read `path`: missing, unreadable, larger than [`MAX_SECRETS_BYTES`] or not a file this game wrote,
        /// it starts empty. A row whose secret does not make its own key is dropped; past [`MAX_SECRET_ROWS`]
        /// only the newest are kept.
        pub fn load(path: &Path) -> MarkSecrets {
            Self::read(path).unwrap_or_default()
        }

        /// As [`load`](Self::load), except that a file which is there and is not understood is an error rather
        /// than an empty set, so a writer does not overwrite it: one that cannot be read (an I/O error other
        /// than not found), is past [`MAX_SECRETS_BYTES`], is not a marks file, or has another version (a later
        /// build's). Only a missing file is an empty set.
        pub fn read(path: &Path) -> std::io::Result<MarkSecrets> {
            let Some(bytes) = read_bounded(path)? else { return Ok(MarkSecrets::default()) };
            let not_understood = |why: &str| {
                log::warn!("plan marks: {} {why}; it is left as it is", path.display());
                std::io::Error::new(std::io::ErrorKind::InvalidData, format!("plan marks: {why}"))
            };
            let file = serde_json::from_slice::<SecretsFile>(&bytes).map_err(|_| not_understood("is not a marks file"))?;
            if file.version != SECRETS_VERSION {
                return Err(not_understood("is a version this build does not know"));
            }
            let mut rows: Vec<(MarkKey, MarkSecret)> = file
                .rows
                .iter()
                .filter_map(|r| {
                    let key = MarkKey(hex32(&r.mark)?);
                    let secret = MarkSecret(hex32(&r.secret)?);
                    (secret.key() == Some(key)).then_some((key, secret))
                })
                .collect();
            if rows.len() > MAX_SECRET_ROWS {
                rows.drain(..rows.len() - MAX_SECRET_ROWS);
            }
            Ok(MarkSecrets { rows })
        }

        /// Keep `secret` for `key` as the newest row, dropping the oldest past [`MAX_SECRET_ROWS`].
        pub fn insert(&mut self, key: MarkKey, secret: MarkSecret) {
            self.rows.retain(|(k, _)| *k != key);
            self.rows.push((key, secret));
            if self.rows.len() > MAX_SECRET_ROWS {
                self.rows.drain(..self.rows.len() - MAX_SECRET_ROWS);
            }
        }

        /// The secret kept for `key`.
        pub fn secret_for(&self, key: &MarkKey) -> Option<&MarkSecret> {
            self.rows.iter().find(|(k, _)| k == key).map(|(_, s)| s)
        }

        #[cfg(test)]
        pub fn len(&self) -> usize {
            self.rows.len()
        }

        #[cfg(test)]
        pub fn is_empty(&self) -> bool {
            self.rows.is_empty()
        }

        /// The kept keys, oldest first.
        #[cfg(test)]
        pub fn keys(&self) -> impl Iterator<Item = &MarkKey> {
            self.rows.iter().map(|(k, _)| k)
        }

        /// Write durably and privately: a 0600 temporary file beside `path`, synced, renamed over it, then the
        /// folder synced. A crash leaves the old file or the new one, never a torn one.
        pub fn save(&self, path: &Path) -> std::io::Result<()> {
            let file = SecretsFile {
                version: SECRETS_VERSION,
                rows: self
                    .rows
                    .iter()
                    .map(|(k, s)| SecretRow { mark: hex::encode(k.0), secret: hex::encode(s.0) })
                    .collect(),
            };
            let bytes = serde_json::to_vec(&file).map_err(std::io::Error::other)?;
            write_private_atomic(path, &bytes)
        }
    }

    /// The file's bytes if it is there (`None`: missing). Past [`MAX_SECRETS_BYTES`] is an error: the size is
    /// checked before the read, and the read itself stops one byte past the bound (a file that grows in
    /// between is refused). Any other I/O error is an error.
    fn read_bounded(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        // S11b G3b (H3) — the one bounded read.
        crate::bounded::read_file(path, MAX_SECRETS_BYTES).map_err(|e| {
            if e.kind() != std::io::ErrorKind::FileTooLarge {
                return e;
            }
            log::warn!("plan marks: {} is larger than its bound; it is left as it is", path.display());
            std::io::Error::new(std::io::ErrorKind::InvalidData, "plan marks: larger than its bound")
        })
    }

    /// Write `bytes` to `path` privately (0600) and durably: a temporary file beside it, synced, renamed over
    /// it, the folder synced. The secrets file's write, and the folio's (`folio::Folio::save`).
    pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| std::io::Error::other("no random source"))?;
        let tmp = dir.join(format!(".{name}.{}.tmp", hex::encode(nonce)));
        let commit = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = crate::fsync::open_written(&mut opts, &tmp)?;
            f.write_all(bytes)?;
            crate::fsync::sync_written(&f)?;
            drop(f);
            std::fs::rename(&tmp, path)?;
            crate::fsync::sync_dir(dir)?;
            Ok(())
        };
        let result = commit();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests;
