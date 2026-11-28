//! Verifying one signed record, and folding the membership records into who the admins are.

use std::collections::{BTreeMap, HashSet};

use nostr::{Event, EventId, Kind, PublicKey};

use super::records::{parse_request, Body, Request, ADMIN_RECORD_KIND};

// ─── Verification ───────────────────────────────────────────────────────────

/// Why a record was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// Not [`ADMIN_RECORD_KIND`].
    WrongKind,
    /// The id or the signature does not check.
    BadSignature,
    /// No `role` tag, or one the game does not know.
    UnknownRole,
    /// A tag the role does not carry, a repeated or missing field, or a value that does not parse.
    Malformed(String),
    /// A grant naming more than one capability.
    MoreThanOneLine,
    /// A capability the game does not know.
    UnknownCapability,
    /// A grant of the reserved `Sats` slot: refused even from an admin.
    ReservedCapability,
    /// Made for another install.
    OtherInstall,
    /// The readable content is not the request it carries (the check phrase does not match).
    CheckPhraseMismatch,
    /// A self-signed claim while an admin already exists (or one not signed by its subject).
    NotFromZeroAdmins,
    /// Signed by a key that is not an admin of this machine.
    NotAnAdmin,
    /// Would remove the last admin, or remove someone who is not one.
    CannotRemove,
    /// The whole-computer lock is in place: membership is read from the system record, which
    /// nothing in the game writes.
    LockedForTheComputer,
    /// The store could not be written.
    Io(String),
    /// A household file could not be read, or holds a damaged row: nothing is written over it until
    /// it is fixed (fail closed).
    Unreadable,
    /// A record with this id is already in the history: ignored.
    Duplicate,
    /// A `limits` record made from a limit set that has since changed (another grown-up's change
    /// came first), or one that names no set: refused, so the page can show the current state
    /// (S10a review fix D-R8).
    SettingsChanged,
}

impl RecordError {
    /// Whether a row that fails with this error is damage (the file is not what the game wrote)
    /// rather than a whole record that simply does not count here.
    pub(super) fn is_damage(&self) -> bool {
        matches!(
            self,
            RecordError::WrongKind
                | RecordError::BadSignature
                | RecordError::UnknownRole
                | RecordError::Malformed(_)
                | RecordError::MoreThanOneLine
                | RecordError::UnknownCapability
                | RecordError::ReservedCapability
        )
    }
}

/// A record whose signature, kind, role, install and readable content all checked, and whose
/// signer was trusted by the membership it was checked against. Only [`verify_record`] makes one.
#[derive(Clone, Debug)]
pub struct VerifiedRecord {
    id: EventId,
    signer: PublicKey,
    pub(super) request: Request,
}

impl VerifiedRecord {
    pub fn id(&self) -> EventId {
        self.id
    }
    pub fn signer(&self) -> PublicKey {
        self.signer
    }
    pub fn request(&self) -> &Request {
        &self.request
    }
    pub fn body(&self) -> &Body {
        &self.request.body
    }
}

/// Verify one record against this install and the membership trusted before it:
/// kind, id and signature, a known role, the install, the readable content (the check phrase of
/// the request shown) and the signer. A self-signed `admin-claim` is accepted only from zero
/// admins; an `admin-remove` never removes the last admin; every other record must be signed by a
/// member of `trusted`.
pub fn verify_record(
    ev: &Event,
    install_id: &str,
    trusted: &Membership,
) -> Result<VerifiedRecord, RecordError> {
    if ev.kind != Kind::Custom(ADMIN_RECORD_KIND) {
        return Err(RecordError::WrongKind);
    }
    ev.verify().map_err(|_| RecordError::BadSignature)?;
    let request = parse_request(ev, install_id)?;
    if ev.content != request.readable() {
        return Err(RecordError::CheckPhraseMismatch);
    }
    match &request.body {
        Body::AdminClaim { .. } => {
            if !trusted.is_empty() {
                return Err(RecordError::NotFromZeroAdmins);
            }
        }
        Body::AdminRemove { subject } => {
            if !trusted.is_admin(&ev.pubkey) {
                return Err(RecordError::NotAnAdmin);
            }
            if !trusted.is_admin(subject) || trusted.len() <= 1 {
                return Err(RecordError::CannotRemove);
            }
        }
        _ => {
            if !trusted.is_admin(&ev.pubkey) {
                return Err(RecordError::NotAnAdmin);
            }
        }
    }
    Ok(VerifiedRecord { id: ev.id, signer: ev.pubkey, request })
}

// ─── Membership ─────────────────────────────────────────────────────────────

/// One admin of this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminEntry {
    /// "Ask on my phone each time I play here": never restore this admin's play session.
    pub ask_each_time: bool,
}

/// Who the admins of this machine are, as folded from the signed membership records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Membership {
    admins: BTreeMap<PublicKey, AdminEntry>,
}

impl Membership {
    pub fn is_empty(&self) -> bool {
        self.admins.is_empty()
    }
    pub fn len(&self) -> usize {
        self.admins.len()
    }
    pub fn is_admin(&self, pk: &PublicKey) -> bool {
        self.admins.contains_key(pk)
    }
    pub fn asks_each_time(&self, pk: &PublicKey) -> bool {
        self.admins.get(pk).is_some_and(|e| e.ask_each_time)
    }
    pub fn admins(&self) -> impl Iterator<Item = &PublicKey> {
        self.admins.keys()
    }

    pub(super) fn apply(&mut self, rec: &VerifiedRecord) {
        match rec.body() {
            Body::AdminClaim { ask_each_time } => {
                self.admins.insert(rec.signer(), AdminEntry { ask_each_time: *ask_each_time });
            }
            Body::AdminAdd { subject, ask_each_time } => {
                self.admins.insert(*subject, AdminEntry { ask_each_time: *ask_each_time });
            }
            Body::AdminRemove { subject } => {
                self.admins.remove(subject);
            }
            _ => {}
        }
    }
}

/// Fold membership records in the order they were accepted (the file's order), each verified
/// against the membership trusted before it. Anything that is not a membership record, or does
/// not verify, is skipped.
/// An id already folded is ignored (F6).
pub fn fold_membership(events: &[Event], install_id: &str) -> (Membership, Vec<VerifiedRecord>) {
    let mut m = Membership::default();
    let mut accepted = Vec::new();
    let mut seen = HashSet::new();
    for ev in events {
        if !seen.insert(ev.id) {
            continue;
        }
        match verify_record(ev, install_id, &m) {
            Ok(rec) if rec.request.role().is_membership() => {
                m.apply(&rec);
                accepted.push(rec);
            }
            Ok(_) => {}
            Err(e) => log::warn!("[admin] membership record {} ignored: {e:?}", ev.id),
        }
    }
    (m, accepted)
}
