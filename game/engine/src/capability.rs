//! Tier 3 S10a (G1): capabilities, grants and limits (spec §7.5; build plan S10 decisions 6, 7).
//!
//! `can = granted(by an admin of this machine) && !limited(by an admin) && allowed(by the operator)`,
//! default deny for every step-up line. Each line is its own [`Capability`]; a grant opens exactly
//! one; there is no bulk grant. A [`Grant`] is made only inside this module, from a record
//! [`crate::admin::verify_record`] accepted ([`Grant::from_verified`] is private). `can` is evaluated
//! from the household's records at every call: nothing derived from them outlives a record change,
//! so a revoke takes effect at the next question.
//!
//! - `LanPlay` is the one line allowed with no grant, and only on a machine with no admin. It is a
//!   line for the whole machine (its grant names no persona).
//! - `Sats` is a reserved slot only: no grant for it verifies, even from an admin, and `can` never
//!   allows it. `PlayerSlot.charter_allows_sats` is a separate, untouched flag.
//! - With no admin, nothing is offered as a step up ([`offers_step_up`]).
//! - Limits can only turn things off: a limit line is `off` or absent, and no limit makes `can`
//!   true where it was false.
//! - A removed admin's grants, approvals and "admins I know" no longer count; their revokes and
//!   limits still do (the household folds that, `admin::fold`).
//! - Under the restricted policy ([`Household::restricted`]: a household file that cannot be read)
//!   every limit is on, nothing is granted or approved, and guests are off.
//!
//! Native only.
#![cfg(not(target_arch = "wasm32"))]
// The callers are S10a G2b (approvals), G3 (limits and chat at the entry points) and G4 (the admin
// page); G1 builds and tests the resolver.
#![allow(dead_code)]

use std::collections::{BTreeSet, HashSet};

use nostr::{EventId, PublicKey};

use crate::admin::{Body, Household, VerifiedRecord};

/// A step-up line (§7.5). Append-only; `Sats` is a reserved slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    NameTravels,
    TravelBeyondContacts,
    Sats,
    ChatAnyone,
    LanPlay,
}

impl Capability {
    pub const ALL: [Capability; 5] = [
        Capability::NameTravels,
        Capability::TravelBeyondContacts,
        Capability::Sats,
        Capability::ChatAnyone,
        Capability::LanPlay,
    ];

    /// The tag value in a grant record.
    pub fn name(self) -> &'static str {
        match self {
            Capability::NameTravels => "name-travels",
            Capability::TravelBeyondContacts => "travel-beyond-contacts",
            Capability::Sats => "reserved-1",
            Capability::ChatAnyone => "chat-anyone",
            Capability::LanPlay => "lan-play",
        }
    }

    pub fn parse(s: &str) -> Option<Capability> {
        Capability::ALL.into_iter().find(|c| c.name() == s)
    }

    /// The reserved slot: never granted, never offered, never allowed.
    pub fn is_reserved(self) -> bool {
        matches!(self, Capability::Sats)
    }

    /// A line for the whole machine rather than one persona (`LanPlay`, B29).
    pub fn is_machine_wide(self) -> bool {
        matches!(self, Capability::LanPlay)
    }

    /// The words on the request ("Let <who> <line>, ...").
    pub fn line(self) -> &'static str {
        match self {
            Capability::NameTravels => "put a name on Plans that leave a world",
            Capability::TravelBeyondContacts => "travel and send letters beyond contacts",
            Capability::Sats => "use a reserved line",
            Capability::ChatAnyone => "chat with people who are not contacts",
            Capability::LanPlay => "play with other machines on the local network",
        }
    }

    /// The limit that turns this line off as well (§7.5's switches). `LanPlay` has none here: the
    /// two play limits hold at the doors and join arms (S10a G3a). `NameTravels` has none either:
    /// `PlansOut` limits file export only and is checked at the export (`allowed(.., PlansOut)`),
    /// so an in-world claim of past marks checks the grant on its own.
    pub fn limited_by(self) -> Option<Limit> {
        match self {
            Capability::ChatAnyone => Some(Limit::TypedChat),
            Capability::TravelBeyondContacts => Some(Limit::Railway),
            Capability::NameTravels | Capability::Sats | Capability::LanPlay => None,
        }
    }
}

/// How long a grant lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrantScope {
    /// Until the game closes (held in memory only).
    Once,
    /// Until it is withdrawn (or its expiry).
    Standing,
}

impl GrantScope {
    pub fn as_str(self) -> &'static str {
        match self {
            GrantScope::Once => "once",
            GrantScope::Standing => "standing",
        }
    }
    pub fn parse(s: &str) -> Option<GrantScope> {
        match s {
            "once" => Some(GrantScope::Once),
            "standing" => Some(GrantScope::Standing),
            _ => None,
        }
    }
}

/// The limit switches (§7.5). Each defaults to allowed; a `limits` record can only turn one off.
/// Guests are their own setting ([`GuestLevel`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Limit {
    PlayOthersWorlds,
    HostForOthers,
    Railway,
    PlansIn,
    PlansOut,
    TypedChat,
    GrownUpPanel,
}

impl Limit {
    pub const ALL: [Limit; 7] = [
        Limit::PlayOthersWorlds,
        Limit::HostForOthers,
        Limit::Railway,
        Limit::PlansIn,
        Limit::PlansOut,
        Limit::TypedChat,
        Limit::GrownUpPanel,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Limit::PlayOthersWorlds => "play-in-other-worlds",
            Limit::HostForOthers => "host-for-others",
            Limit::Railway => "railway",
            Limit::PlansIn => "plans-in",
            Limit::PlansOut => "plans-out",
            Limit::TypedChat => "typed-chat",
            Limit::GrownUpPanel => "grown-up-panel",
        }
    }

    pub fn parse(s: &str) -> Option<Limit> {
        Limit::ALL.into_iter().find(|l| l.name() == s)
    }

    pub fn line(self) -> &'static str {
        match self {
            Limit::PlayOthersWorlds => "play in other people's worlds",
            Limit::HostForOthers => "host for others",
            Limit::Railway => "railway travel",
            Limit::PlansIn => "bring Plans in from files",
            Limit::PlansOut => "send Plans out to files",
            Limit::TypedChat => "typed chat",
            Limit::GrownUpPanel => "the Grown-up panel",
        }
    }
}

/// Whether guests may sign in on this machine (§7.6; read by S15). Default: local game only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GuestLevel {
    Off,
    #[default]
    LocalOnly,
    LocalAndGrants,
}

impl GuestLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            GuestLevel::Off => "off",
            GuestLevel::LocalOnly => "local",
            GuestLevel::LocalAndGrants => "local-and-grants",
        }
    }
    pub fn parse(s: &str) -> Option<GuestLevel> {
        [GuestLevel::Off, GuestLevel::LocalOnly, GuestLevel::LocalAndGrants]
            .into_iter()
            .find(|g| g.as_str() == s)
    }
    pub fn line(self) -> &'static str {
        match self {
            GuestLevel::Off => "off",
            GuestLevel::LocalOnly => "local game only",
            GuestLevel::LocalAndGrants => "local game and what their own grants allow",
        }
    }
}

/// Who is asking: a persona, or a seat with no persona (nothing to attach a grant to).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerRef {
    Persona(PublicKey),
    NoPersona,
}

impl PlayerRef {
    fn subject(&self) -> Option<PublicKey> {
        match self {
            PlayerRef::Persona(pk) => Some(*pk),
            PlayerRef::NoPersona => None,
        }
    }
}

/// What `can` is asked against: the household, the time, and the world operator's rule.
#[derive(Clone, Copy, Debug)]
pub struct PolicyCtx<'a> {
    pub household: &'a Household,
    /// Unix seconds, for grant expiry.
    pub now: u64,
    /// Whether this world's operator allows the line (an operator can only tighten).
    pub operator_allows: bool,
}

/// One accepted grant. Made only by [`Grant::from_verified`] (private), from a verified record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    id: EventId,
    signer: PublicKey,
    subject: Option<PublicKey>,
    capability: Capability,
    scope: GrantScope,
    expires: Option<u64>,
}

impl Grant {
    /// The only constructor: a grant record the verifier accepted.
    fn from_verified(rec: &VerifiedRecord) -> Option<Grant> {
        match rec.body() {
            Body::Grant { subject, capability, scope, expires } if !capability.is_reserved() => Some(Grant {
                id: rec.id(),
                signer: rec.signer(),
                subject: *subject,
                capability: *capability,
                scope: *scope,
                expires: *expires,
            }),
            _ => None,
        }
    }

    pub fn id(&self) -> EventId {
        self.id
    }
    pub fn signer(&self) -> PublicKey {
        self.signer
    }
    pub fn subject(&self) -> Option<PublicKey> {
        self.subject
    }
    pub fn capability(&self) -> Capability {
        self.capability
    }
    pub fn scope(&self) -> GrantScope {
        self.scope
    }
    fn live(&self, now: u64) -> bool {
        self.expires.is_none_or(|e| now < e)
    }
}

/// The records that count and are not withdrawn, in acceptance order. Every one was signed by an
/// admin when it was accepted; a removal has already ended that admin's grants, approvals and
/// "admins I know", while their revokes and limits stay (D-G1-1).
///
/// A revoke withdraws the record it names. A revoke of a grant ([`Body::RevokeGrant`]) also ends
/// every earlier grant for the line it names (the same persona and capability), whichever scope it
/// was given with (D-G4a-4): a revoke from the page ends the permission, not one of its copies. The
/// line is read from the revoke itself, never from its target (S10a review fix D-R1): the target
/// may be gone (a `Once` grant after a restart, or a removed admin's grant), and the line must stay
/// withdrawn. A grant signed after the revoke starts the line afresh.
///
/// A revoke withdraws only a permission (S10a review fix D-R11): a plain revoke whose target is
/// here and is not a grant or an approval (a limits row, a switch, another revoke), or a revoke of
/// a grant whose target is here and is not a grant on the line it signs, is ignored. So is a revoke
/// whose target is a membership row (a claim, an add or a removal; D-R23): that row is on disk,
/// only not among these records, so it is not "gone" and the line the revoke signs is not ended. Its readable
/// line says it stops a permission, so it must never lift a limit. The store refuses both when
/// they are kept ([`revoke_target`]); one written into the file by hand is ignored here.
fn active(h: &Household) -> impl Iterator<Item = &VerifiedRecord> {
    let records = h.records();
    let mut withdrawn: HashSet<EventId> = HashSet::new();
    for (at, r) in records.iter().enumerate() {
        match (r.body(), revoke_target(h, r.body())) {
            (_, RevokeTarget::Mismatch) => {}
            (Body::Revoke { record }, _) => {
                withdrawn.insert(*record);
            }
            (Body::RevokeGrant { subject, capability, .. }, _) => {
                let target_line = Some((*subject, *capability));
                for earlier in &records[..at] {
                    if grant_line(earlier) == target_line {
                        withdrawn.insert(earlier.id());
                    }
                }
            }
            _ => {}
        }
    }
    records.iter().filter(move |r| !withdrawn.contains(&r.id()))
}

/// The line (persona and capability) of a grant record.
fn grant_line(r: &VerifiedRecord) -> Option<(Option<PublicKey>, Capability)> {
    Grant::from_verified(r).map(|g| (g.subject, g.capability))
}

/// What a revoke's target is among `records` (S10a review fix D-R11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RevokeTarget {
    /// Not a revoke, or a target it may withdraw: a plain revoke of a grant or an approval, a
    /// revoke of a grant on the line it signs.
    Applies,
    /// The target is not among the records (a `Once` grant after a restart, a removed admin's
    /// grant): a revoke of a grant still ends the line it signs (D-R1).
    Absent,
    /// The target is here and is something else: a limits row, a switch, another revoke, a grant
    /// on another line. The revoke counts for nothing.
    Mismatch,
}

/// Where `body`'s target stands among `records` (the fold and the store both ask).
pub(crate) fn revoke_target(h: &Household, body: &Body) -> RevokeTarget {
    let find = |id: &EventId| h.records().iter().find(|r| r.id() == *id);
    let verdict = |ok: bool| if ok { RevokeTarget::Applies } else { RevokeTarget::Mismatch };
    // The membership rows are not among the records, so an id that is one of them is not absent: it
    // is a row of the wrong kind, and a revoke naming it counts for nothing (S10a review fix D-R23).
    // Only an id that is in no record kind at all is absent.
    let absent = |id: &EventId| {
        if h.is_membership_record(*id) { RevokeTarget::Mismatch } else { RevokeTarget::Absent }
    };
    match body {
        Body::Revoke { record } => find(record).map_or_else(
            || absent(record),
            |t| verdict(matches!(t.body(), Body::Grant { .. } | Body::Approve { .. })),
        ),
        Body::RevokeGrant { record, subject, capability } => find(record)
            .map_or_else(|| absent(record), |t| verdict(grant_line(t) == Some((*subject, *capability)))),
        _ => RevokeTarget::Applies,
    }
}

/// The grants in force now (not withdrawn, signed by a current admin). None under the restricted
/// policy.
pub fn grants(h: &Household) -> Vec<Grant> {
    if h.restricted() {
        return Vec::new();
    }
    // A current admin, as well as the fold's removal rule: belt and braces.
    active(h).filter(|r| h.is_admin(&r.signer())).filter_map(Grant::from_verified).collect()
}

/// Whether `player` may use `cap` now. Evaluated from the records at each call.
pub fn can(player: &PlayerRef, cap: Capability, ctx: &PolicyCtx<'_>) -> bool {
    let h = ctx.household;
    if cap.is_reserved() || !ctx.operator_allows || h.restricted() {
        return false;
    }
    if cap == Capability::LanPlay && !h.has_admin() {
        return true;
    }
    let subject = if cap.is_machine_wide() {
        None
    } else {
        match player.subject() {
            Some(pk) => Some(pk),
            // A seat with no persona can be given nothing.
            None => return false,
        }
    };
    let granted = grants(h)
        .iter()
        .any(|g| g.capability == cap && g.subject == subject && g.live(ctx.now));
    granted && cap.limited_by().is_none_or(|l| allowed(h, player, l))
}

/// Whether a step up is offered anywhere ("Ask" beside a locked thing). Never with no admin, never
/// for the reserved slot, and not for `ChatAnyone` until grants travel on the wire (decision 8:
/// the server caps every remote seat at `Approved`, so the line could not work yet).
pub fn offers_step_up(h: &Household, cap: Capability) -> bool {
    h.has_admin() && !h.locked() && !cap.is_reserved() && cap != Capability::ChatAnyone
}

/// The limits in force for `player`: the machine-wide ones, and their own (the tighter wins:
/// both apply). A seat with no persona takes the machine-wide ones.
pub fn limits_for(h: &Household, player: &PlayerRef) -> BTreeSet<Limit> {
    if h.restricted() {
        return Limit::ALL.into_iter().collect();
    }
    let mut machine: Option<&BTreeSet<Limit>> = None;
    let mut own: Option<&BTreeSet<Limit>> = None;
    let me = player.subject();
    for r in active(h) {
        if let Body::Limits { subject, off, .. } = r.body() {
            match subject {
                None => machine = Some(off),
                Some(s) if Some(*s) == me => own = Some(off),
                Some(_) => {}
            }
        }
    }
    machine.into_iter().chain(own).flatten().copied().collect()
}

/// Whether `limit` leaves `player` allowed (the default) or an admin turned it off.
pub fn allowed(h: &Household, player: &PlayerRef, limit: Limit) -> bool {
    !limits_for(h, player).contains(&limit)
}

/// The limits of the seats at one screen (Tier 3 S10a G3b-1): seat 0 is the persona signed in
/// (signed out: none); every other seat has no persona and takes the machine-wide limits. Read at
/// a draw site from the household watch's copy, refreshed at every watch tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatLimits {
    own: BTreeSet<Limit>,
    machine: BTreeSet<Limit>,
}

impl Default for SeatLimits {
    /// Before the household is first read, every limit is on (fails closed).
    fn default() -> SeatLimits {
        SeatLimits { own: Limit::ALL.into_iter().collect(), machine: Limit::ALL.into_iter().collect() }
    }
}

impl SeatLimits {
    pub fn of(h: &Household, owner: Option<&PublicKey>) -> SeatLimits {
        let own = owner.map_or(PlayerRef::NoPersona, |pk| PlayerRef::Persona(*pk));
        SeatLimits { own: limits_for(h, &own), machine: limits_for(h, &PlayerRef::NoPersona) }
    }

    /// Whether `limit` leaves local seat `seat` allowed.
    pub fn allows(&self, seat: usize, limit: Limit) -> bool {
        let set = if seat == 0 { &self.own } else { &self.machine };
        !set.contains(&limit)
    }
}

/// The guests setting (latest machine-wide record; default local game only).
pub fn guest_level(h: &Household) -> GuestLevel {
    if h.restricted() {
        return GuestLevel::Off;
    }
    active(h)
        .filter_map(|r| match r.body() {
            Body::Limits { subject: None, guests: Some(g), .. } => Some(*g),
            _ => None,
        })
        .last()
        .unwrap_or_default()
}

/// "New contacts need my yes": on unless the latest signed switch by an admin turned it off.
pub fn approval_switch_on(h: &Household) -> bool {
    if h.restricted() {
        return true;
    }
    active(h)
        .filter_map(|r| match r.body() {
            Body::ApprovalSwitch { on } => Some(*on),
            _ => None,
        })
        .last()
        .unwrap_or(true)
}

/// Guardian copy (GC-1, world-chat spec §3.4): the key `persona`'s own chat is copied to, and the
/// relays it goes over, from the latest `chat-copy` record for `persona` signed by a current admin.
/// `None` when there is none, when the latest turned it off, and when the household cannot be read:
/// a broken file never forces a copy on (the limits fail closed separately).
pub fn chat_copy(h: &Household, persona: &PublicKey) -> Option<(PublicKey, Vec<String>)> {
    if h.restricted() {
        return None;
    }
    active(h)
        .filter(|r| h.is_admin(&r.signer()))
        .filter_map(|r| match r.body() {
            Body::ChatCopy { subject, to, relays } if subject == persona => Some(to.map(|t| (t, relays.clone()))),
            _ => None,
        })
        .last()
        .flatten()
}

/// Whether an admin approved `subject` to play here (`contact == None`) or to count `contact`.
pub fn approved(h: &Household, subject: &PublicKey, contact: Option<&PublicKey>) -> bool {
    if h.restricted() {
        return false;
    }
    active(h).filter(|r| h.is_admin(&r.signer())).any(|r| {
        matches!(r.body(), Body::Approve { subject: s, contact: c } if s == subject && c.as_ref() == contact)
    })
}

/// The contacts an admin approved `subject` to count (each `approve` record naming a contact).
pub fn approved_contacts(h: &Household, subject: &PublicKey) -> BTreeSet<PublicKey> {
    if h.restricted() {
        return BTreeSet::new();
    }
    active(h)
        .filter(|r| h.is_admin(&r.signer()))
        .filter_map(|r| match r.body() {
            Body::Approve { subject: s, contact: Some(c) } if s == subject => Some(*c),
            _ => None,
        })
        .collect()
}

/// The step-up lines the admin page offers (S10a G4a): every line [`offers_step_up`] offers, so
/// never the reserved `Sats` slot and never `ChatAnyone` (decision 8), and nothing with no admin.
pub fn page_lines(h: &Household) -> Vec<Capability> {
    Capability::ALL.into_iter().filter(|c| offers_step_up(h, *c)).collect()
}

/// One approval in force, as the admin page lists it (with a Revoke).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Approval {
    pub id: EventId,
    pub subject: PublicKey,
    /// `None`: "may play here"; otherwise the contact they may count.
    pub contact: Option<PublicKey>,
}

/// Every approval in force (not withdrawn, signed by a current admin), in acceptance order.
pub fn approvals(h: &Household) -> Vec<Approval> {
    if h.restricted() {
        return Vec::new();
    }
    active(h)
        .filter(|r| h.is_admin(&r.signer()))
        .filter_map(|r| match r.body() {
            Body::Approve { subject, contact } => Some(Approval { id: r.id(), subject: *subject, contact: *contact }),
            _ => None,
        })
        .collect()
}

/// The limits the latest record for exactly `subject` turned off (`None`: the whole computer), not
/// merged with the machine-wide ones. A new `limits` record replaces this set, so the admin page
/// signs the whole set each time one switch changes.
pub fn own_limits(h: &Household, subject: Option<&PublicKey>) -> BTreeSet<Limit> {
    active(h)
        .filter_map(|r| match r.body() {
            Body::Limits { subject: s, off, .. } if s.as_ref() == subject => Some(off.clone()),
            _ => None,
        })
        .last()
        .unwrap_or_default()
}

/// The sequence number of the limit set [`own_limits`] reads for exactly `subject` (`None`: the
/// whole computer, guests included): 0 when there is none. A new `limits` record names it as its
/// base and is refused if it has changed (S10a review fix D-R8).
pub fn limits_base(h: &Household, subject: Option<&PublicKey>) -> u64 {
    active(h)
        .filter(|r| matches!(r.body(), Body::Limits { subject: s, .. } if s.as_ref() == subject))
        .last()
        .and_then(|r| h.seq_of(r.id()))
        .unwrap_or(0)
}

/// The admin's "admins I know" (latest signed list; read by S15).
pub fn admins_i_know(h: &Household) -> BTreeSet<PublicKey> {
    if h.restricted() {
        return BTreeSet::new();
    }
    active(h)
        .filter(|r| h.is_admin(&r.signer()))
        .filter_map(|r| match r.body() {
            Body::AdminsIKnow { keys } => Some(keys.clone()),
            _ => None,
        })
        .last()
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "capability_tests.rs"]
mod tests;
