//! The household record's vocabulary: its kind, roles, bodies and the [`Request`] the game shows,
//! with the exact tags it signs and the strict parse back from an event's tags.

use std::collections::{BTreeMap, BTreeSet};

use nostr::{Event, EventBuilder, EventId, Kind, PublicKey, Tag, Timestamp, ToBech32};
use sha2::{Digest, Sha256};

use super::verify::RecordError;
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
    ClearCarried,
    /// Guardian copy (GC-1): copy one persona's own chat to an admin's key, or stop.
    ChatCopy,
}

impl Role {
    pub const ALL: [Role; 11] = [
        Role::AdminClaim,
        Role::AdminAdd,
        Role::AdminRemove,
        Role::Grant,
        Role::Revoke,
        Role::Approve,
        Role::Limits,
        Role::ApprovalSwitch,
        Role::AdminsIKnow,
        Role::ClearCarried,
        Role::ChatCopy,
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
            Role::ClearCarried => "clear-carried",
            Role::ChatCopy => "chat-copy",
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
    /// Withdraw an earlier record that is not a grant (an approval): exactly that record.
    Revoke { record: EventId },
    /// Withdraw a grant, and with it every earlier grant for the same line (`subject` and
    /// `capability`, D-G4a-4). The line is signed with the revoke (S10a review fix D-R1), so its
    /// meaning does not depend on the target row still being there: after a restart a `Once` target
    /// is gone, and a removal ends a removed admin's grants, but the line stays withdrawn.
    RevokeGrant { record: EventId, subject: Option<PublicKey>, capability: Capability },
    /// `subject` may play here (no contact), or may count `contact` in their book.
    Approve { subject: PublicKey, contact: Option<PublicKey> },
    /// Limits for one persona, or for the whole machine (no subject). Lines can only be `off`.
    Limits { subject: Option<PublicKey>, off: BTreeSet<Limit>, guests: Option<GuestLevel> },
    /// "New contacts need my yes."
    ApprovalSwitch { on: bool },
    /// The admin's signed list of admins whose say-so this machine accepts (§7.6; read by S15).
    AdminsIKnow { keys: BTreeSet<PublicKey> },
    /// Clear the old Signet blocks carried on this computer (D-G2a-3), signed like every other
    /// change (S10a review fix D-R7) and applied under the writers' lock by
    /// [`HouseholdStore::clear_carried`](super::HouseholdStore::clear_carried).
    ClearCarried,
    /// Guardian copy (GC-1, world-chat spec §3.4): copy `subject`'s own chat (what they said and
    /// what was said to them) to `to` over `relays` (1 to 3 `wss://` relays, never AxeNStax's own).
    /// `to: None` (with no relays) turns it off. The latest such record for a subject wins.
    ChatCopy { subject: PublicKey, to: Option<PublicKey>, relays: Vec<String> },
}

/// The most relays a guardian-copy record may name.
pub const CHAT_COPY_MAX_RELAYS: usize = 3;

/// Whether `relays` is a relay list a guardian-copy record may carry: 1 to
/// [`CHAT_COPY_MAX_RELAYS`] distinct `wss://` URLs, none of them AxeNStax's own relay (linted like
/// [`crate::world_room::lint_relays`]: nothing may be dropped).
pub fn chat_copy_relays_ok(relays: &[String]) -> bool {
    let distinct: BTreeSet<&String> = relays.iter().collect();
    (1..=CHAT_COPY_MAX_RELAYS).contains(&relays.len())
        && distinct.len() == relays.len()
        && relays.iter().all(|r| r.starts_with("wss://") && r.trim() == r)
        && crate::world_room::lint_relays(relays).is_ok_and(|l| l.dropped.is_empty() && l.kept.len() == relays.len())
}

impl Body {
    pub fn role(&self) -> Role {
        match self {
            Body::AdminClaim { .. } => Role::AdminClaim,
            Body::AdminAdd { .. } => Role::AdminAdd,
            Body::AdminRemove { .. } => Role::AdminRemove,
            Body::Grant { .. } => Role::Grant,
            Body::Revoke { .. } | Body::RevokeGrant { .. } => Role::Revoke,
            Body::Approve { .. } => Role::Approve,
            Body::Limits { .. } => Role::Limits,
            Body::ApprovalSwitch { .. } => Role::ApprovalSwitch,
            Body::AdminsIKnow { .. } => Role::AdminsIKnow,
            Body::ClearCarried => Role::ClearCarried,
            Body::ChatCopy { .. } => Role::ChatCopy,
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
    /// A `limits` record only: the sequence number of the limit set it replaces (0: none), so a
    /// replacement made from a set that has since changed is refused (S10a review fix D-R8). Set
    /// by [`Household::request`](super::Household::request); [`HouseholdStore::add_record`]
    /// (super::HouseholdStore::add_record) refuses a `limits` record without one.
    pub base: Option<u64>,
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
const T_BASE: &str = "base";
const T_TO: &str = "to";
const T_RELAY: &str = "relay";

impl Request {
    pub fn new(install_id: &str, created_at: u64, body: Body) -> Request {
        Request { install_id: install_id.to_string(), created_at, body, base: None }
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
            Body::RevokeGrant { record, subject, capability } => {
                rows.push(vec![T_RECORD.to_string(), record.to_hex()]);
                if let Some(s) = subject {
                    rows.push(vec![T_SUBJECT.to_string(), s.to_hex()]);
                }
                rows.push(vec![T_CAP.to_string(), capability.name().to_string()]);
            }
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
                if let Some(b) = self.base {
                    rows.push(vec![T_BASE.to_string(), b.to_string()]);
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
            Body::ClearCarried => {}
            Body::ChatCopy { subject, to, relays } => {
                rows.push(vec![T_SUBJECT.to_string(), subject.to_hex()]);
                if let Some(t) = to {
                    rows.push(vec![T_TO.to_string(), t.to_hex()]);
                }
                for r in relays {
                    rows.push(vec![T_RELAY.to_string(), r.clone()]);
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
            Body::RevokeGrant { record, subject, capability } => {
                let who = subject.as_ref().map_or_else(|| "this computer".to_string(), short_key);
                format!("Stop letting {who} {} (permission {}).", capability.line(), &record.to_hex()[..12])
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
            Body::ClearCarried => "Clear the old Signet blocks carried on this computer.".to_string(),
            Body::ChatCopy { subject, to: Some(to), .. } => {
                format!("Copy {}'s chat to {}.", short_key(subject), short_key(to))
            }
            Body::ChatCopy { subject, to: None, .. } => format!("Stop copying {}'s chat.", short_key(subject)),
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

/// "npub1abcdef…wxyz": the short key every surface shows beside a name.
pub fn short_key(pk: &PublicKey) -> String {
    match pk.to_bech32() {
        Ok(n) if n.len() > 16 => format!("{}…{}", &n[..11], &n[n.len() - 4..]),
        Ok(n) => n,
        Err(_) => "an unknown key".to_string(),
    }
}

fn parse_pk(v: &str) -> Result<PublicKey, RecordError> {
    PublicKey::from_hex(v).map_err(|_| RecordError::Malformed(format!("bad key {v}")))
}

/// Parse an event's tags back into a [`Request`] for `install_id`, strictly: every tag must belong
/// to the role, single-valued fields appear once, and nothing else is carried.
pub(super) fn parse_request(ev: &Event, install_id: &str) -> Result<Request, RecordError> {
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
    let mut base = None;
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
            let record = EventId::from_hex(&id).map_err(|_| RecordError::Malformed("record id".into()))?;
            // A revoke of a grant names its line (D-R1); one that names none withdraws exactly its
            // record (a persona with no capability is left over and refused below).
            match one(&mut fields, T_CAP)? {
                None => Body::Revoke { record },
                Some(cap) => {
                    let capability = Capability::parse(&cap).ok_or(RecordError::UnknownCapability)?;
                    if capability.is_reserved() {
                        return Err(RecordError::ReservedCapability);
                    }
                    let subject = one(&mut fields, T_SUBJECT)?.map(|s| parse_pk(&s)).transpose()?;
                    if capability.is_machine_wide() != subject.is_none() {
                        return Err(RecordError::Malformed("revoke subject".into()));
                    }
                    Body::RevokeGrant { record, subject, capability }
                }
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
            base = one(&mut fields, T_BASE)?
                .map(|b| b.parse::<u64>().map_err(|_| RecordError::Malformed("base".into())))
                .transpose()?;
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
        Role::ClearCarried => Body::ClearCarried,
        Role::ChatCopy => {
            let subject = parse_pk(&need(one(&mut fields, T_SUBJECT)?, T_SUBJECT)?)?;
            let to = one(&mut fields, T_TO)?.map(|t| parse_pk(&t)).transpose()?;
            let relays: Vec<String> =
                fields.remove(T_RELAY).unwrap_or_default().into_iter().map(str::to_string).collect();
            let fits = match to {
                Some(_) => chat_copy_relays_ok(&relays),
                None => relays.is_empty(),
            };
            if !fits {
                return Err(RecordError::Malformed("chat-copy relays".into()));
            }
            Body::ChatCopy { subject, to, relays }
        }
    };
    if let Some(k) = fields.keys().next() {
        return Err(RecordError::Malformed(format!("tag {k} does not belong to {}", role.as_str())));
    }
    if install != install_commitment(install_id) {
        return Err(RecordError::OtherInstall);
    }
    let req = Request { install_id: install_id.to_string(), created_at: ev.created_at.as_secs(), body, base };
    // The tags must be exactly the canonical ones (no reordering or duplicates hidden by parsing).
    if req.tag_rows() != rows {
        return Err(RecordError::Malformed("tags are not canonical".into()));
    }
    Ok(req)
}
