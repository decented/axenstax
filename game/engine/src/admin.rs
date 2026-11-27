//! Tier 3 S10a (G1): the machine admin and the household's signed records.
//!
//! Spec: `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md` §7.3 to §7.5, and
//! the build plan's S10 section (decisions 1, 2, 6, 7, 13). The game asks "who signed this?", never
//! "is this a child?": everything here is a record signed by a persona, checked by signature.
//!
//! - **Records.** One event kind, [`ADMIN_RECORD_KIND`], carries every household record; its `role`
//!   tag says which ([`Role`]). The game shows the request on its own screen first (who, what, once
//!   or always) with a four-word **check phrase** derived from the record's canonical fields
//!   ([`Request::check_phrase`]); the same phrase is in the record's readable content, and
//!   [`verify_record`] refuses a record whose content is not exactly the request it carries.
//! - **Who signs.** Records are signed over the separate **permissions pairing**
//!   ([`permissions_scope`], app name [`PERMISSIONS_APP_NAME`], session file
//!   `profile/admin_session.json`), never the player's play pairing (whose allow list cannot sign
//!   this kind). The permissions pairing is QR only: [`restore_permissions_session`] refuses a
//!   session the signer was never asked to scope.
//! - **Membership.** The first claim is an atomic transition from zero admins: a self-signed
//!   `admin-claim` is accepted only while no admin exists. Every later `admin-add` / `admin-remove`
//!   verifies against the membership trusted before it ([`fold_membership`]). The last admin cannot
//!   be removed by a record; recovery is the file's removal ([`RECOVERY_TEXT`]).
//! - **Where it lives.** The system record (Linux `/etc/axenstax/admin.json`, Windows
//!   `%ProgramData%\axenstax\admin.json`) is read first and, when present, the per-user
//!   `profile/admin.json` is ignored. S10a has the reader only; nothing writes the system record.
//!   Grants, approvals, limits and the approval switch live in `profile/grants.json` (0600, atomic).
//!   `Once` grants are held in memory only and end when the game closes.
//! - **Order.** Every kept row carries a sequence number shared by both files, and the records are
//!   folded in that order: each is judged by the membership in force when it was accepted. Removing
//!   an admin ends their grants, approvals, "admins I know" and switch-off for good; their revokes,
//!   limits and switch-on keep counting until a remaining admin signs otherwise (D-G1-1).
//! - **Fail closed.** A file that cannot be read, or holds a damaged row, is never read as empty:
//!   an unreadable membership locks the household (administered, nobody is an admin, no claim), an
//!   unreadable `grants.json` is the restricted policy (every limit on, no grant), and neither file
//!   is written over until it is fixed.
//! - **Writers** hold one advisory lock (`profile/household.lock`) from the re-read through the
//!   durable write; **readers** re-read whenever either file changed ([`HouseholdStore::household`]).
//! - **The install id never leaves this machine.** Records carry [`install_commitment`] instead.
//!
//! Native only: none of this reaches the web build.
#![cfg(not(target_arch = "wasm32"))]
// S10a G1 builds the records, verifier and store; their callers are G2b (the persona gate),
// G3 (limits at the entry points, chat) and G4 (the admin page and permissions pairing UI).
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use nostr::{Event, EventBuilder, EventId, Kind, NostrSigner, PublicKey, Tag, Timestamp, ToBech32};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use signet_nip46_client::{BunkerSession, SessionOptions, SignScope};

use crate::capability::{Capability, GrantScope, GuestLevel, Limit};

/// The event kind of every household record (claim, add, remove, grant, revoke, approve, limits,
/// the approval switch, "admins I know").
///
/// Picked 2026-11-26 from the unused range beside the engine's own kinds (27420 join challenge,
/// 27421 claim, 27422 admin command, 27423 console login): nothing in the engine, the sites or the
/// identity app's scope table uses 27424. It is in the ephemeral range (20000 to 29999), so a relay
/// that were ever handed one would not keep it, and the game never publishes it: records are
/// signed over the permissions pairing and stored only in this machine's profile. It is never
/// 30420 (the attestation kind): no attestation verifier accepts it and [`verify_record`] accepts
/// no other kind.
pub const ADMIN_RECORD_KIND: u16 = 27424;

/// The signer-visible app name of the permissions pairing (never the player's "Axe'n'Stax").
pub const PERMISSIONS_APP_NAME: &str = "Axe'n'Stax permissions";

/// The one line every player-facing page may say about recovery (§7.3). The steps live in the spec
/// and the operator's reference only.
pub const RECOVERY_TEXT: &str =
    "If you lose your signer, whoever administers this computer can reset the game's admin.";

/// Version of `admin.json` / `grants.json` (2: rows carry their sequence number). Any other
/// version reads as damaged (fail closed).
const FILE_VERSION: u32 = 2;

/// The domain of [`install_commitment`].
const INSTALL_DOMAIN: &str = "axenstax-household-v1";

/// What a record carries in place of the install id: HMAC-SHA256 keyed by the install id over
/// `"axenstax-household-v1"`, hex. The signer receives the record's readable sentence, its check
/// words, its role and fields (persona keys, a capability, a time) and this commitment; never the
/// install id, which stays in this machine's profile.
pub fn install_commitment(install_id: &str) -> String {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<Sha256>::new_from_slice(install_id.as_bytes()).expect("HMAC accepts any key length");
    mac.update(INSTALL_DOMAIN.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// The allow list of the permissions pairing: the household record kind and nothing else.
pub fn permissions_scope() -> SignScope {
    SignScope::kinds([ADMIN_RECORD_KIND])
}

/// The permissions pairing's own session file (never `signet_session.json`).
pub fn admin_session_path() -> PathBuf {
    crate::data_dir::profile_dir().join("admin_session.json")
}

/// Begin the permissions pairing (QR only): the `nostrconnect://` URI to show and the pending
/// session, which asks the signer for [`ADMIN_RECORD_KIND`] only. There is no paste path: a
/// `bunker://` URI cannot carry `perms`. Offline until the session is first used.
pub fn begin_permissions_qr<I: IntoIterator<Item = String>>(
    relays: I,
) -> Result<(String, BunkerSession), signet_nip46_client::Error> {
    BunkerSession::pair_nostrconnect(
        relays,
        PERMISSIONS_APP_NAME,
        SessionOptions::default(),
        permissions_scope(),
    )
}

/// Restore the permissions pairing from `path`. `Ok(None)` when there is no file. A session the
/// signer was not asked to scope (an unscoped file, or one paired for other kinds) is refused: the
/// permissions pairing is QR only.
pub fn restore_permissions_session(path: &Path) -> Result<Option<BunkerSession>, String> {
    let Some(session) =
        crate::signet::native_signer::restore_signer_from(path, SessionOptions::default(), permissions_scope())?
    else {
        return Ok(None);
    };
    if !session.signer_scoped() {
        return Err("the permissions pairing is QR only; pair it again by QR".to_string());
    }
    Ok(Some(session))
}

// ─── Roles and requests ─────────────────────────────────────────────────────

/// What a household record is. Every role is its own tag value; an unknown role is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    AdminClaim,
    AdminAdd,
    AdminRemove,
    Grant,
    Revoke,
    Approve,
    Limits,
    ApprovalSwitch,
    AdminsIKnow,
}

impl Role {
    pub const ALL: [Role; 9] = [
        Role::AdminClaim,
        Role::AdminAdd,
        Role::AdminRemove,
        Role::Grant,
        Role::Revoke,
        Role::Approve,
        Role::Limits,
        Role::ApprovalSwitch,
        Role::AdminsIKnow,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::AdminClaim => "admin-claim",
            Role::AdminAdd => "admin-add",
            Role::AdminRemove => "admin-remove",
            Role::Grant => "grant",
            Role::Revoke => "revoke",
            Role::Approve => "approve",
            Role::Limits => "limits",
            Role::ApprovalSwitch => "approval-switch",
            Role::AdminsIKnow => "admins-i-know",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == s)
    }

    /// Records that change who the admins are (kept in `admin.json`).
    pub fn is_membership(self) -> bool {
        matches!(self, Role::AdminClaim | Role::AdminAdd | Role::AdminRemove)
    }
}

/// The body of a request: what is being signed, per role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// "I look after Axe'n'Stax on this computer." Self-signed; accepted only from zero admins.
    AdminClaim { ask_each_time: bool },
    /// Add an admin (or re-add one to change their "ask each time" option).
    AdminAdd { subject: PublicKey, ask_each_time: bool },
    /// Remove an admin (never the last one).
    AdminRemove { subject: PublicKey },
    /// One capability line for one persona (`LanPlay`: for the whole machine, no subject).
    Grant {
        subject: Option<PublicKey>,
        capability: Capability,
        scope: GrantScope,
        expires: Option<u64>,
    },
    /// Withdraw an earlier record (a grant or an approval).
    Revoke { record: EventId },
    /// `subject` may play here (no contact), or may count `contact` in their book.
    Approve { subject: PublicKey, contact: Option<PublicKey> },
    /// Limits for one persona, or for the whole machine (no subject). Lines can only be `off`.
    Limits { subject: Option<PublicKey>, off: BTreeSet<Limit>, guests: Option<GuestLevel> },
    /// "New contacts need my yes."
    ApprovalSwitch { on: bool },
    /// The admin's signed list of admins whose say-so this machine accepts (§7.6; read by S15).
    AdminsIKnow { keys: BTreeSet<PublicKey> },
}

impl Body {
    pub fn role(&self) -> Role {
        match self {
            Body::AdminClaim { .. } => Role::AdminClaim,
            Body::AdminAdd { .. } => Role::AdminAdd,
            Body::AdminRemove { .. } => Role::AdminRemove,
            Body::Grant { .. } => Role::Grant,
            Body::Revoke { .. } => Role::Revoke,
            Body::Approve { .. } => Role::Approve,
            Body::Limits { .. } => Role::Limits,
            Body::ApprovalSwitch { .. } => Role::ApprovalSwitch,
            Body::AdminsIKnow { .. } => Role::AdminsIKnow,
        }
    }
}

/// A request the game shows and asks the admin's signer to sign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// This install's id. Local only: the record carries [`install_commitment`] of it.
    pub install_id: String,
    pub created_at: u64,
    pub body: Body,
}

const T_ROLE: &str = "role";
const T_INSTALL: &str = "install";
const T_SUBJECT: &str = "p";
const T_CAP: &str = "cap";
const T_SCOPE: &str = "scope";
const T_EXPIRES: &str = "expires";
const T_RECORD: &str = "e";
const T_CONTACT: &str = "contact";
const T_OFF: &str = "off";
const T_GUESTS: &str = "guests";
const T_SWITCH: &str = "switch";
const T_KNOW: &str = "know";
const T_ASK: &str = "ask-each-time";

impl Request {
    pub fn new(install_id: &str, created_at: u64, body: Body) -> Request {
        Request { install_id: install_id.to_string(), created_at, body }
    }

    pub fn role(&self) -> Role {
        self.body.role()
    }

    /// The record's tags, in canonical order (role, the install commitment, then the body's fields).
    pub fn tag_rows(&self) -> Vec<Vec<String>> {
        let mut rows = vec![
            vec![T_ROLE.to_string(), self.role().as_str().to_string()],
            vec![T_INSTALL.to_string(), install_commitment(&self.install_id)],
        ];
        let yes_no = |b: bool| if b { "yes" } else { "no" }.to_string();
        match &self.body {
            Body::AdminClaim { ask_each_time } => {
                rows.push(vec![T_ASK.to_string(), yes_no(*ask_each_time)]);
            }
            Body::AdminAdd { subject, ask_each_time } => {
                rows.push(vec![T_SUBJECT.to_string(), subject.to_hex()]);
                rows.push(vec![T_ASK.to_string(), yes_no(*ask_each_time)]);
            }
            Body::AdminRemove { subject } => rows.push(vec![T_SUBJECT.to_string(), subject.to_hex()]),
            Body::Grant { subject, capability, scope, expires } => {
                if let Some(s) = subject {
                    rows.push(vec![T_SUBJECT.to_string(), s.to_hex()]);
                }
                rows.push(vec![T_CAP.to_string(), capability.name().to_string()]);
                rows.push(vec![T_SCOPE.to_string(), scope.as_str().to_string()]);
                if let Some(e) = expires {
                    rows.push(vec![T_EXPIRES.to_string(), e.to_string()]);
                }
            }
            Body::Revoke { record } => rows.push(vec![T_RECORD.to_string(), record.to_hex()]),
            Body::Approve { subject, contact } => {
                rows.push(vec![T_SUBJECT.to_string(), subject.to_hex()]);
                if let Some(c) = contact {
                    rows.push(vec![T_CONTACT.to_string(), c.to_hex()]);
                }
            }
            Body::Limits { subject, off, guests } => {
                if let Some(s) = subject {
                    rows.push(vec![T_SUBJECT.to_string(), s.to_hex()]);
                }
                for l in off {
                    rows.push(vec![T_OFF.to_string(), l.name().to_string()]);
                }
                if let Some(g) = guests {
                    rows.push(vec![T_GUESTS.to_string(), g.as_str().to_string()]);
                }
            }
            Body::ApprovalSwitch { on } => {
                rows.push(vec![T_SWITCH.to_string(), if *on { "on" } else { "off" }.to_string()]);
            }
            Body::AdminsIKnow { keys } => {
                for k in keys {
                    rows.push(vec![T_KNOW.to_string(), k.to_hex()]);
                }
            }
        }
        rows
    }

    /// The canonical content the check phrase is derived from: the kind, the time and every tag.
    fn canonical(&self) -> Vec<u8> {
        let doc = serde_json::json!([ADMIN_RECORD_KIND, self.created_at, self.tag_rows()]);
        doc.to_string().into_bytes()
    }

    /// The four-word check phrase the game shows beside the request ("Long Hollow Bright Rise"),
    /// from the Feast word lists. A different request (role, subject, capability, scope, install,
    /// time) gives a different phrase with high probability; the verifier compares the whole
    /// readable text, so any difference is refused, not only a phrase clash.
    pub fn check_phrase(&self) -> String {
        let h = Sha256::digest(self.canonical());
        format!("{} {}", crate::feast::two_words(h[0], h[1]), crate::feast::two_words(h[2], h[3]))
    }

    /// The plain sentence a signer that shows content shows.
    pub fn sentence(&self) -> String {
        match &self.body {
            Body::AdminClaim { .. } => "I look after Axe'n'Stax on this computer.".to_string(),
            Body::AdminAdd { subject, .. } => {
                format!("Add {} as an admin of this computer.", short_key(subject))
            }
            Body::AdminRemove { subject } => {
                format!("Remove {} as an admin of this computer.", short_key(subject))
            }
            Body::Grant { subject, capability, scope, .. } => {
                let who = subject.as_ref().map_or_else(|| "this computer".to_string(), short_key);
                let how = match scope {
                    GrantScope::Once => "until the game closes",
                    GrantScope::Standing => "until it is withdrawn",
                };
                format!("Let {who} {}, {how}.", capability.line())
            }
            Body::Revoke { record } => {
                format!("Withdraw the permission {}.", &record.to_hex()[..12])
            }
            Body::Approve { subject, contact: None } => format!("{} may play here.", short_key(subject)),
            Body::Approve { subject, contact: Some(c) } => {
                format!("{} may play with {}.", short_key(subject), short_key(c))
            }
            Body::Limits { subject, off, guests } => {
                let who = subject.as_ref().map_or_else(|| "everyone on this computer".to_string(), short_key);
                let lines: Vec<&str> = off.iter().map(|l| l.line()).collect();
                let mut s = if lines.is_empty() {
                    format!("Limits for {who}: none.")
                } else {
                    format!("Turn off for {who}: {}.", lines.join(", "))
                };
                if let Some(g) = guests {
                    s.push_str(&format!(" Guests: {}.", g.line()));
                }
                s
            }
            Body::ApprovalSwitch { on } => {
                format!("New contacts need my yes: {}.", if *on { "on" } else { "off" })
            }
            Body::AdminsIKnow { keys } => format!("Admins I know: {}.", keys.len()),
        }
    }

    /// The record's readable content: the sentence and the check phrase the game showed.
    pub fn readable(&self) -> String {
        format!("{} Check words: {}.", self.sentence(), self.check_phrase())
    }

    /// The unsigned event for `signer` (the admin's persona).
    pub fn unsigned(&self, signer: PublicKey) -> Result<nostr::UnsignedEvent, String> {
        let tags = self
            .tag_rows()
            .into_iter()
            .map(|row| Tag::parse(row).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(EventBuilder::new(Kind::Custom(ADMIN_RECORD_KIND), self.readable())
            .tags(tags)
            .custom_created_at(Timestamp::from(self.created_at))
            // A record may name its own signer (an admin re-adding themself, a self-signed request
            // a test forges); rust-nostr strips such a `p` tag unless told not to.
            .allow_self_tagging()
            .build(signer))
    }
}

/// Ask the permissions pairing to sign `req`: the production entry point. Only a QR permissions
/// pairing (scoped by the signer, allow list exactly [`permissions_scope`]) is asked; anything
/// else is refused before the first call to the signer (`get_public_key` included).
pub async fn sign_request(session: &BunkerSession, req: &Request) -> Result<Event, String> {
    if !session.signer_scoped() || session.allow_list() != &permissions_scope() {
        return Err("only the permissions pairing (paired by QR) signs household records".to_string());
    }
    sign_request_with(session, req).await
}

/// Ask `signer` to sign `req` (a local `Keys` in tests), and accept only the record asked for: the
/// returned event must be exactly the expected one (kind, tags, content, time and the signer's key,
/// so the same id) with a valid signature.
pub(crate) async fn sign_request_with<S: NostrSigner>(signer: &S, req: &Request) -> Result<Event, String> {
    let pk = signer.get_public_key().await.map_err(|e| e.to_string())?;
    let mut expected = req.unsigned(pk)?;
    let expected_id = expected.id();
    let ev = signer.sign_event(expected.clone()).await.map_err(|e| e.to_string())?;
    if ev.verify().is_err() {
        return Err("the signer's answer does not verify".to_string());
    }
    let same = ev.id == expected_id
        && ev.pubkey == expected.pubkey
        && ev.kind == expected.kind
        && ev.created_at == expected.created_at
        && ev.content == expected.content
        && ev.tags == expected.tags;
    if !same {
        return Err("the signer returned a different record from the one shown".to_string());
    }
    Ok(ev)
}

/// "npub1abcdef…wxyz": the short key every surface shows beside a name.
pub fn short_key(pk: &PublicKey) -> String {
    match pk.to_bech32() {
        Ok(n) if n.len() > 16 => format!("{}…{}", &n[..11], &n[n.len() - 4..]),
        Ok(n) => n,
        Err(_) => "an unknown key".to_string(),
    }
}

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
}

impl RecordError {
    /// Whether a row that fails with this error is damage (the file is not what the game wrote)
    /// rather than a whole record that simply does not count here.
    fn is_damage(&self) -> bool {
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
    request: Request,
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

fn parse_pk(v: &str) -> Result<PublicKey, RecordError> {
    PublicKey::from_hex(v).map_err(|_| RecordError::Malformed(format!("bad key {v}")))
}

/// Parse an event's tags back into a [`Request`] for `install_id`, strictly: every tag must belong
/// to the role, single-valued fields appear once, and nothing else is carried.
fn parse_request(ev: &Event, install_id: &str) -> Result<Request, RecordError> {
    let rows: Vec<Vec<String>> = ev.tags.iter().map(|t| t.as_slice().to_vec()).collect();
    let mut fields: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in &rows {
        if row.len() != 2 {
            return Err(RecordError::Malformed(format!("tag {row:?}")));
        }
        fields.entry(row[0].as_str()).or_default().push(row[1].as_str());
    }
    let roles = fields.remove(T_ROLE).unwrap_or_default();
    let [role] = roles.as_slice() else { return Err(RecordError::UnknownRole) };
    let role = Role::parse(role).ok_or(RecordError::UnknownRole)?;
    fn one(fields: &mut BTreeMap<&str, Vec<&str>>, k: &str) -> Result<Option<String>, RecordError> {
        match fields.remove(k).unwrap_or_default().as_slice() {
            [] => Ok(None),
            [v] => Ok(Some(v.to_string())),
            _ => Err(RecordError::Malformed(format!("repeated {k}"))),
        }
    }
    let install = one(&mut fields, T_INSTALL)?.ok_or(RecordError::Malformed("no install".into()))?;
    let need = |v: Option<String>, k: &str| v.ok_or(RecordError::Malformed(format!("no {k}")));
    let ask = |v: Option<String>| match v.as_deref() {
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        _ => Err(RecordError::Malformed("ask-each-time".into())),
    };
    let body = match role {
        Role::AdminClaim => Body::AdminClaim { ask_each_time: ask(one(&mut fields, T_ASK)?)? },
        Role::AdminAdd => Body::AdminAdd {
            subject: parse_pk(&need(one(&mut fields, T_SUBJECT)?, T_SUBJECT)?)?,
            ask_each_time: ask(one(&mut fields, T_ASK)?)?,
        },
        Role::AdminRemove => {
            Body::AdminRemove { subject: parse_pk(&need(one(&mut fields, T_SUBJECT)?, T_SUBJECT)?)? }
        }
        Role::Grant => {
            let caps = fields.remove(T_CAP).unwrap_or_default();
            let cap = match caps.as_slice() {
                [c] => *c,
                [] => return Err(RecordError::Malformed("no cap".into())),
                _ => return Err(RecordError::MoreThanOneLine),
            };
            let capability = Capability::parse(cap).ok_or(RecordError::UnknownCapability)?;
            if capability.is_reserved() {
                return Err(RecordError::ReservedCapability);
            }
            let subject = one(&mut fields, T_SUBJECT)?.map(|s| parse_pk(&s)).transpose()?;
            // LanPlay is a line for the whole machine; every other line names one persona.
            if capability.is_machine_wide() != subject.is_none() {
                return Err(RecordError::Malformed("grant subject".into()));
            }
            let scope = GrantScope::parse(&need(one(&mut fields, T_SCOPE)?, T_SCOPE)?)
                .ok_or(RecordError::Malformed("scope".into()))?;
            let expires = one(&mut fields, T_EXPIRES)?
                .map(|e| e.parse::<u64>().map_err(|_| RecordError::Malformed("expires".into())))
                .transpose()?;
            Body::Grant { subject, capability, scope, expires }
        }
        Role::Revoke => {
            let id = need(one(&mut fields, T_RECORD)?, T_RECORD)?;
            Body::Revoke {
                record: EventId::from_hex(&id).map_err(|_| RecordError::Malformed("record id".into()))?,
            }
        }
        Role::Approve => Body::Approve {
            subject: parse_pk(&need(one(&mut fields, T_SUBJECT)?, T_SUBJECT)?)?,
            contact: one(&mut fields, T_CONTACT)?.map(|c| parse_pk(&c)).transpose()?,
        },
        Role::Limits => {
            let subject = one(&mut fields, T_SUBJECT)?.map(|s| parse_pk(&s)).transpose()?;
            let mut off = BTreeSet::new();
            for name in fields.remove(T_OFF).unwrap_or_default() {
                let l = Limit::parse(name).ok_or(RecordError::Malformed(format!("limit {name}")))?;
                if !off.insert(l) {
                    return Err(RecordError::Malformed(format!("repeated limit {name}")));
                }
            }
            let guests = one(&mut fields, T_GUESTS)?
                .map(|g| GuestLevel::parse(&g).ok_or(RecordError::Malformed("guests".into())))
                .transpose()?;
            // Guests are a setting for the whole machine.
            if guests.is_some() && subject.is_some() {
                return Err(RecordError::Malformed("guests for one persona".into()));
            }
            Body::Limits { subject, off, guests }
        }
        Role::ApprovalSwitch => Body::ApprovalSwitch {
            on: match one(&mut fields, T_SWITCH)?.as_deref() {
                Some("on") => true,
                Some("off") => false,
                _ => return Err(RecordError::Malformed("switch".into())),
            },
        },
        Role::AdminsIKnow => {
            let mut keys = BTreeSet::new();
            for k in fields.remove(T_KNOW).unwrap_or_default() {
                keys.insert(parse_pk(k)?);
            }
            Body::AdminsIKnow { keys }
        }
    };
    if let Some(k) = fields.keys().next() {
        return Err(RecordError::Malformed(format!("tag {k} does not belong to {}", role.as_str())));
    }
    if install != install_commitment(install_id) {
        return Err(RecordError::OtherInstall);
    }
    let req = Request { install_id: install_id.to_string(), created_at: ev.created_at.as_secs(), body };
    // The tags must be exactly the canonical ones (no reordering or duplicates hidden by parsing).
    if req.tag_rows() != rows {
        return Err(RecordError::Malformed("tags are not canonical".into()));
    }
    Ok(req)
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

    fn apply(&mut self, rec: &VerifiedRecord) {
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

// ─── Files ──────────────────────────────────────────────────────────────────

/// Where the records live. The system path is a parameter (never an environment override), so a
/// test points it at a temporary file.
#[derive(Clone, Debug)]
pub struct AdminPaths {
    /// The whole-computer record, read first; `None` where the system has no such place.
    pub system: Option<PathBuf>,
    /// `profile/admin.json`.
    pub user: PathBuf,
    /// `profile/grants.json`.
    pub grants: PathBuf,
}

impl AdminPaths {
    /// The real paths: the system record for this OS, and the profile files.
    pub fn for_this_machine() -> AdminPaths {
        AdminPaths::in_profile(&crate::data_dir::profile_dir(), system_record_path())
    }

    /// The profile files under `profile`, with `system` as the whole-computer record.
    pub fn in_profile(profile: &Path, system: Option<PathBuf>) -> AdminPaths {
        AdminPaths { system, user: profile.join("admin.json"), grants: profile.join("grants.json") }
    }

    /// The writers' advisory lock, `profile/household.lock` (beside `admin.json`).
    pub fn lock_file(&self) -> PathBuf {
        self.user.with_file_name("household.lock")
    }
}

/// The whole-computer record's place: Linux `/etc/axenstax/admin.json`, Windows
/// `%ProgramData%\axenstax\admin.json`. None elsewhere (Android, macOS: §7.10).
///
/// Known limit (Windows, not built now): the build has no known-folder binding, so ProgramData is
/// taken from the environment the game was started with. Resolve it through the OS
/// (`SHGetKnownFolderPath(FOLDERID_ProgramData)`) before Windows ships.
pub fn system_record_path() -> Option<PathBuf> {
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    {
        Some(PathBuf::from("/etc/axenstax/admin.json"))
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Some(base.join("axenstax").join("admin.json"))
    }
    #[cfg(not(any(all(target_os = "linux", not(target_os = "android")), windows)))]
    {
        None
    }
}

/// One kept record and its place in the household's history. The sequence number is shared by
/// `admin.json` and `grants.json` (and this game's `Once` grants), so the two files fold in the
/// order their records were accepted.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Row {
    /// 0 for a row of a whole-computer record written without one (folded first).
    #[serde(default)]
    seq: u64,
    event: Event,
}

/// `admin.json` (and the system record).
#[derive(Serialize, Deserialize, Default)]
struct AdminFile {
    version: u32,
    install_id: String,
    records: Vec<Row>,
}

/// `grants.json`.
#[derive(Serialize, Deserialize, Default)]
struct GrantsFile {
    version: u32,
    records: Vec<Row>,
}

/// How one file read.
enum FileRead<T> {
    /// Confirmed not there (`NotFound`).
    Absent,
    Value(T),
    /// Any other read error, or contents that are not a file the game wrote.
    Damaged(String),
}

fn read_file<T: for<'de> Deserialize<'de>>(path: &Path, valid: impl Fn(&T) -> bool) -> FileRead<T> {
    match std::fs::read(path) {
        Ok(b) => match serde_json::from_slice::<T>(&b) {
            Ok(v) if valid(&v) => FileRead::Value(v),
            Ok(_) => FileRead::Damaged(format!("{}: unknown version or no install id", path.display())),
            Err(e) => FileRead::Damaged(format!("{}: {e}", path.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => FileRead::Absent,
        Err(e) => FileRead::Damaged(format!("{}: {e}", path.display())),
    }
}

/// Write `v` durably: a private (0600) temporary file beside `path`, synced, renamed over it, then
/// the directory synced. A crash leaves the old file or the new one, never a torn one.
fn write_durable<T: Serialize>(path: &Path, v: &T) -> Result<(), RecordError> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(v).map_err(|e| RecordError::Io(e.to_string()))?;
    let dir = path.parent().ok_or_else(|| RecordError::Io(format!("{}: no folder", path.display())))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", random_install_id()));
    fn commit(dir: &Path, tmp: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(tmp, path)?;
        #[cfg(unix)]
        std::fs::File::open(dir)?.sync_all()?;
        Ok(())
    }
    let result = commit(dir, &tmp, path, &bytes);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|e| RecordError::Io(format!("{}: {e}", path.display())))
}

/// What a file looked like when it was last read: a writer's rename gives a new inode, and any
/// change moves the length or the time. Compared before every policy read (F5). The change time
/// (`ctime`) moves on a chmod or an in-place write whose modification time was put back, and an
/// open-for-read probe sees a file that became unreadable (S10a G2b-fix: a read failure is the
/// restricted policy, so it must be noticed).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stamp {
    Absent,
    Present { len: u64, modified: Option<std::time::SystemTime>, inode: u64, changed: (i64, i64), readable: bool },
    Error(std::io::ErrorKind),
}

fn stamp(path: Option<&Path>) -> Stamp {
    let Some(path) = path else { return Stamp::Absent };
    match std::fs::metadata(path) {
        Ok(m) => {
            #[cfg(unix)]
            let (inode, changed) = {
                use std::os::unix::fs::MetadataExt;
                (m.ino(), (m.ctime(), m.ctime_nsec()))
            };
            #[cfg(not(unix))]
            let (inode, changed) = (0, (0, 0));
            let readable = std::fs::File::open(path).is_ok();
            Stamp::Present { len: m.len(), modified: m.modified().ok(), inode, changed, readable }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Stamp::Absent,
        Err(e) => Stamp::Error(e.kind()),
    }
}

fn stamps(paths: &AdminPaths) -> [Stamp; 3] {
    [stamp(paths.system.as_deref()), stamp(Some(&paths.user)), stamp(Some(&paths.grants))]
}

/// Where the membership was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// No record anywhere: no admin.
    None,
    /// `profile/admin.json`.
    User,
    /// The whole-computer record (the per-user one is ignored).
    System,
    /// A whole-computer record is there but cannot be read, or holds a damaged row. Fails closed:
    /// the machine counts as administered, nobody is an admin, the per-user record is still ignored.
    SystemUnreadable,
    /// No whole-computer record, and `profile/admin.json` cannot be read or holds a damaged row.
    /// Fails closed the same way (never "no admin": no claim, no default LAN play).
    UserUnreadable,
}

fn random_install_id() -> String {
    use nostr::prelude::rand::rngs::OsRng;
    use nostr::prelude::rand::RngCore;
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

/// The household as resolved from the records: membership, and every other verified record that
/// still counts. Capability, limit and approval questions are answered from it at each call
/// (`capability::can` and friends).
#[derive(Clone, Debug)]
pub struct Household {
    source: Source,
    install_id: Option<String>,
    membership: Membership,
    records: Vec<VerifiedRecord>,
    /// `grants.json` read cleanly (absent counts as clean).
    policy_readable: bool,
}

impl Household {
    /// Whether this machine has an admin (a locked household, whose record cannot be read, counts).
    pub fn has_admin(&self) -> bool {
        self.locked() || matches!(self.source, Source::System) || !self.membership.is_empty()
    }
    /// The membership could not be read: administered, nobody is an admin, nothing is written.
    pub fn locked(&self) -> bool {
        matches!(self.source, Source::SystemUnreadable | Source::UserUnreadable)
    }
    /// The restricted policy is in force (the membership is locked, or `grants.json` could not be
    /// read): every limit on, no grant, no approval.
    pub fn restricted(&self) -> bool {
        self.locked() || !self.policy_readable
    }
    pub fn source(&self) -> Source {
        self.source
    }
    pub fn membership(&self) -> &Membership {
        &self.membership
    }
    pub fn is_admin(&self, pk: &PublicKey) -> bool {
        self.membership.is_admin(pk)
    }
    pub fn install_id(&self) -> Option<&str> {
        self.install_id.as_deref()
    }
    /// The non-membership records that count (grants, revokes, approvals, limits, switches,
    /// admins I know), in acceptance order. Empty under the restricted policy.
    pub(crate) fn records(&self) -> &[VerifiedRecord] {
        &self.records
    }
}

/// Records that a removal ends for good (D-G1-1): what a removed admin let happen. Their revokes,
/// limits and switch-on (tightening) keep counting.
fn ends_with_removal(r: &VerifiedRecord) -> bool {
    matches!(
        r.body(),
        Body::Grant { .. } | Body::Approve { .. } | Body::AdminsIKnow { .. } | Body::ApprovalSwitch { on: false }
    )
}

/// The outcome of folding every row in acceptance order.
struct Fold {
    membership: Membership,
    records: Vec<VerifiedRecord>,
    membership_damaged: bool,
    policy_damaged: bool,
}

/// Which list a row came from (also the tie-break order for equal sequence numbers).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    Membership,
    Grants,
    Once,
}

/// Fold the membership rows, `grants.json`'s rows and this game's `Once` grants together, in
/// sequence order: each record is verified against the membership in force when it was accepted.
/// A repeated id is ignored; a damaged row marks its file damaged; a whole record that does not
/// count here (another install, a non-admin, a second claim) is skipped.
fn fold(membership_rows: &[Row], grant_rows: &[Row], once_rows: &[Row], install: &str) -> Fold {
    let mut all: Vec<(u64, Origin, usize, &Event)> = Vec::new();
    for (origin, rows) in [(Origin::Membership, membership_rows), (Origin::Grants, grant_rows), (Origin::Once, once_rows)] {
        all.extend(rows.iter().enumerate().map(|(i, r)| (r.seq, origin, i, &r.event)));
    }
    all.sort_by_key(|&(seq, origin, i, _)| (seq, origin, i));
    let mut out = Fold {
        membership: Membership::default(),
        records: Vec::new(),
        membership_damaged: false,
        policy_damaged: false,
    };
    let mut seen = HashSet::new();
    for (_, origin, _, ev) in all {
        if !seen.insert(ev.id) {
            log::warn!("[admin] record {} repeated; ignored", ev.id);
            continue;
        }
        match verify_record(ev, install, &out.membership) {
            Ok(rec) => {
                let is_membership = rec.request.role().is_membership();
                if is_membership != (origin == Origin::Membership) {
                    log::warn!("[admin] record {} is in the wrong file; ignored", ev.id);
                } else if is_membership {
                    if let Body::AdminRemove { subject } = rec.body() {
                        let gone = *subject;
                        out.records.retain(|r| !(r.signer() == gone && ends_with_removal(r)));
                    }
                    out.membership.apply(&rec);
                } else if origin == Origin::Grants && is_once(&rec) {
                    // A Once grant read from disk ended when the game that got it closed.
                } else {
                    out.records.push(rec);
                }
            }
            Err(e) if e.is_damage() => {
                log::warn!("[admin] record {} is damaged ({e:?}); failing closed", ev.id);
                match origin {
                    Origin::Membership => out.membership_damaged = true,
                    Origin::Grants | Origin::Once => out.policy_damaged = true,
                }
            }
            Err(e) => log::warn!("[admin] record {} ignored: {e:?}", ev.id),
        }
    }
    out
}

/// The household's records on disk and in memory. Every change goes through [`add_record`], which
/// verifies the record against the household as it stands and re-resolves it at once; every read
/// goes through [`household`], which re-reads the files first if either changed.
///
/// [`add_record`]: HouseholdStore::add_record
/// [`household`]: HouseholdStore::household
pub struct HouseholdStore {
    paths: AdminPaths,
    source: Source,
    install_id: Option<String>,
    membership_rows: Vec<Row>,
    grant_rows: Vec<Row>,
    grants_readable: bool,
    /// This household's place in the process's `Once` table ([`ONCE_GRANTS`]): its `grants.json`
    /// path, so every store opened on the same profile reads the same `Once` grants (D-G4a-1).
    once_key: PathBuf,
    /// This household's `Once` grants as of the last resolve, and the table's generation then: a
    /// newer generation re-resolves at the next question.
    once_rows: Vec<Row>,
    once_seen: u64,
    stamps: [Stamp; 3],
    resolved: Household,
    /// Test only: called between the re-read and the write, with the lock held.
    #[cfg(test)]
    pub(crate) pause_before_commit: Option<Box<dyn Fn() + Send>>,
}

/// What the files hold right now.
struct Disk {
    source: Source,
    install_id: Option<String>,
    membership_rows: Vec<Row>,
    grant_rows: Vec<Row>,
    grants_readable: bool,
    stamps: [Stamp; 3],
}

/// Read the files. The system path is read directly; only a confirmed `NotFound` falls back to the
/// per-user record. Any other error, or an invalid file, locks the membership; an unreadable or
/// invalid `grants.json` is the restricted policy. Nothing here writes.
fn read_disk(paths: &AdminPaths) -> Disk {
    // Stamped before reading: a write that lands after this is seen as a change next time.
    let stamps = stamps(paths);
    let valid_admin = |f: &AdminFile| f.version == FILE_VERSION && !f.install_id.is_empty();
    let user = |paths: &AdminPaths| match read_file(&paths.user, valid_admin) {
        FileRead::Value(f) => (Source::User, Some(f)),
        FileRead::Absent => (Source::None, None),
        FileRead::Damaged(e) => {
            log::warn!("[admin] {e}; the household is locked until it is fixed");
            (Source::UserUnreadable, None)
        }
    };
    let (source, admin_file) = match paths.system.as_deref().map(|p| read_file(p, valid_admin)) {
        Some(FileRead::Value(f)) => (Source::System, Some(f)),
        Some(FileRead::Damaged(e)) => {
            log::warn!("[admin] {e}; the household is locked until it is fixed");
            (Source::SystemUnreadable, None)
        }
        Some(FileRead::Absent) | None => user(paths),
    };
    let (install_id, membership_rows) = match admin_file {
        Some(f) => (Some(f.install_id), f.records),
        None => (None, Vec::new()),
    };
    let (grant_rows, grants_readable) =
        match read_file(&paths.grants, |f: &GrantsFile| f.version == FILE_VERSION) {
            FileRead::Value(f) => (f.records, true),
            FileRead::Absent => (Vec::new(), true),
            FileRead::Damaged(e) => {
                log::warn!("[admin] {e}; the restricted policy holds until it is fixed");
                (Vec::new(), false)
            }
        };
    Disk { source, install_id, membership_rows, grant_rows, grants_readable, stamps }
}

impl HouseholdStore {
    /// Read the records: the system record first (when present the per-user one is ignored), then
    /// `grants.json`. A `Once` grant found on disk is dropped (it ended when the game that got it
    /// closed).
    pub fn open(paths: AdminPaths) -> HouseholdStore {
        let disk = read_disk(&paths);
        let mut store = HouseholdStore {
            paths: paths.clone(),
            source: disk.source,
            install_id: disk.install_id,
            membership_rows: disk.membership_rows,
            grant_rows: disk.grant_rows,
            grants_readable: disk.grants_readable,
            once_key: paths.grants.clone(),
            once_rows: Vec::new(),
            once_seen: 0,
            stamps: disk.stamps,
            resolved: Household {
                source: Source::None,
                install_id: None,
                membership: Membership::default(),
                records: Vec::new(),
                policy_readable: true,
            },
            #[cfg(test)]
            pause_before_commit: None,
        };
        store.resolve();
        store
    }

    /// Re-read both files (keeping this game's `Once` grants and an install id not yet written),
    /// so the household is what is on disk now, not a snapshot another store (another screen, or
    /// another copy of the game) has since moved past.
    fn reload(&mut self) {
        let disk = read_disk(&self.paths);
        self.source = disk.source;
        if disk.install_id.is_some() {
            self.install_id = disk.install_id;
        }
        self.membership_rows = disk.membership_rows;
        self.grant_rows = disk.grant_rows;
        self.grants_readable = disk.grants_readable;
        self.stamps = disk.stamps;
        self.resolve();
    }

    /// The household as it stands now: re-read first if either file changed since the last read
    /// (F5), so a revoke made through another store or another copy of the game holds at the next
    /// question; re-resolved if the process's `Once` table changed (a `Once` grant kept, or ended,
    /// through another store).
    pub fn household(&mut self) -> &Household {
        if stamps(&self.paths) != self.stamps {
            self.reload();
        } else if once_generation() != self.once_seen {
            self.resolve();
        }
        &self.resolved
    }

    /// This install's id, made (in memory, written with the first claim) when there is none yet.
    /// Every request is made for it (a record carries only its [`install_commitment`]).
    pub fn install_id(&mut self) -> String {
        self.install_id.get_or_insert_with(random_install_id).clone()
    }

    fn resolve(&mut self) {
        (self.once_seen, self.once_rows) = once_rows_at(&self.once_key);
        let mut source = if self.source == Source::User && self.membership_rows.is_empty() {
            Source::None
        } else {
            self.source
        };
        let mut policy_readable = self.grants_readable;
        let (mut membership, mut records) = (Membership::default(), Vec::new());
        if let Some(install) = &self.install_id {
            let f = fold(&self.membership_rows, &self.grant_rows, &self.once_rows, install);
            if f.membership_damaged {
                source = if source == Source::System { Source::SystemUnreadable } else { Source::UserUnreadable };
            }
            policy_readable &= !f.policy_damaged;
            membership = f.membership;
            records = f.records;
        }
        if matches!(source, Source::SystemUnreadable | Source::UserUnreadable) {
            membership = Membership::default();
        }
        if matches!(source, Source::SystemUnreadable | Source::UserUnreadable) || !policy_readable {
            records.clear();
        }
        self.resolved =
            Household { source, install_id: self.install_id.clone(), membership, records, policy_readable };
    }

    /// The writers' lock: one advisory lock file in the profile, held until the returned file is
    /// dropped.
    fn lock(&self) -> Result<std::fs::File, RecordError> {
        let path = self.paths.lock_file();
        let io = |e: std::io::Error| RecordError::Io(format!("{}: {e}", path.display()));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(io)?;
        f.lock().map_err(io)?;
        Ok(f)
    }

    /// Run `f` under the writers' lock, on the household as it is on disk now (re-read
    /// unconditionally once the lock is held). S10a G2b-fix: the sign-in's final policy read and
    /// its commit, the cached publication at startup, and every deletion of the sign-in files run
    /// here, so a claim or revoke by another copy of the game is ordered before or after them,
    /// never between. `f` must not await, and must not call [`add_record`](Self::add_record)
    /// (a second hold of the lock from this process would wait for ever).
    pub(crate) fn under_writers_lock<R>(&mut self, f: impl FnOnce(&mut HouseholdStore) -> R) -> Result<R, RecordError> {
        let _lock = self.lock()?;
        self.reload();
        Ok(f(self))
    }

    /// The writers' lock file (tests: a second open of it must not get the lock while a commit
    /// runs).
    #[cfg(test)]
    pub(crate) fn lock_path(&self) -> PathBuf {
        self.paths.lock_file()
    }

    fn holds(&self, id: EventId) -> bool {
        self.membership_rows.iter().chain(&self.grant_rows).chain(&self.once_rows).any(|r| r.event.id == id)
    }

    fn next_seq(&self) -> u64 {
        self.membership_rows.iter().chain(&self.grant_rows).chain(&self.once_rows).map(|r| r.seq).max().unwrap_or(0)
            + 1
    }

    /// Keep `ev`: under the writers' lock, re-read the files, verify it against the household as it
    /// stands on disk, and write it durably: membership records in `admin.json`, a `Once` grant in
    /// memory only, everything else in `grants.json`. The household is re-resolved at once, so a
    /// revoke stops its grant at the next question. A locked household, or a policy record while
    /// `grants.json` cannot be read, is refused and nothing is written. An id already in the
    /// history is ignored ([`RecordError::Duplicate`]).
    pub fn add_record(&mut self, ev: Event) -> Result<(), RecordError> {
        let _lock = self.lock()?;
        self.reload();
        if self.resolved.locked() {
            return Err(RecordError::Unreadable);
        }
        let install = self.install_id.clone().ok_or(RecordError::OtherInstall)?;
        if self.holds(ev.id) {
            return Err(RecordError::Duplicate);
        }
        let rec = verify_record(&ev, &install, &self.resolved.membership)?;
        let is_membership = rec.request.role().is_membership();
        if is_membership && self.source == Source::System {
            return Err(RecordError::LockedForTheComputer);
        }
        if !is_membership && self.resolved.restricted() {
            return Err(RecordError::Unreadable);
        }
        #[cfg(test)]
        if let Some(pause) = &self.pause_before_commit {
            pause();
        }
        let row = Row { seq: self.next_seq(), event: ev };
        if is_membership {
            let mut rows = self.membership_rows.clone();
            rows.push(row);
            write_durable(&self.paths.user, &AdminFile { version: FILE_VERSION, install_id: install, records: rows })?;
        } else if is_once(&rec) {
            keep_once(&self.once_key, row);
        } else {
            let mut rows = self.grant_rows.clone();
            rows.push(row);
            write_durable(&self.paths.grants, &GrantsFile { version: FILE_VERSION, records: rows })?;
        }
        // Still under the lock: read back what was written.
        self.reload();
        Ok(())
    }
}

fn is_once(r: &VerifiedRecord) -> bool {
    matches!(r.body(), Body::Grant { scope: GrantScope::Once, .. })
}

// ─── `Once` grants (D-G4a-1) ────────────────────────────────────────────────

/// The process's `Once` grants: ONE table shared by every [`HouseholdStore`] the game opens (the
/// join rules, the doors, chat, the persona gate, the grown-ups page), keyed by the household's
/// `grants.json` path, with a generation that moves at every change so a long-lived store sees
/// it at its next question. Never written to disk: it ends when the game closes
/// ([`end_once_grants`]), and a revoke of a `Once` grant's record ends it at once (the fold).
struct OnceTable {
    generation: u64,
    rows: Vec<(PathBuf, Row)>,
}

static ONCE_GRANTS: std::sync::Mutex<OnceTable> =
    std::sync::Mutex::new(OnceTable { generation: 0, rows: Vec::new() });

fn once_table() -> std::sync::MutexGuard<'static, OnceTable> {
    ONCE_GRANTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn once_generation() -> u64 {
    once_table().generation
}

/// The table's generation and the `Once` rows kept for the household at `key`.
fn once_rows_at(key: &Path) -> (u64, Vec<Row>) {
    let t = once_table();
    (t.generation, t.rows.iter().filter(|(k, _)| k == key).map(|(_, r)| r.clone()).collect())
}

/// Keep a verified `Once` grant (called under the writers' lock by [`HouseholdStore::add_record`]).
fn keep_once(key: &Path, row: Row) {
    let mut t = once_table();
    t.rows.push((key.to_path_buf(), row));
    t.generation += 1;
}

/// The game closes: every `Once` grant ends. Nothing is written.
pub fn end_once_grants() {
    let mut t = once_table();
    t.rows.clear();
    t.generation += 1;
}

/// [`end_once_grants`] for one household only (a test's profile; tests share the process).
#[cfg(test)]
pub(crate) fn end_once_grants_at(paths: &AdminPaths) {
    let mut t = once_table();
    t.rows.retain(|(k, _)| *k != paths.grants);
    t.generation += 1;
}

#[cfg(test)]
#[path = "admin_test_rig.rs"]
pub(crate) mod test_rig;

#[cfg(test)]
#[path = "admin_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "admin_store_tests.rs"]
mod store_tests;
