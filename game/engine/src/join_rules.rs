//! Tier 3 S10a (G3a): joins and doors without host proof.
//!
//! Build plan S10, decisions 5, 10 and 16; safeguarding spec §7.5 ("what S10a enforces, and what
//! waits for join proof"). Nothing here proves who is hosting: a host persona counts as known only
//! where the engine already verifies it (an online contact or invite join at `Ready`, a server whose
//! operator the joiner pinned).
//!
//! - **The host's doors** ([`HostDoors`], read by `HostedServer` for every Fray join, after the
//!   join's persona has verified and its block and sign-in rules have passed). "Host Game"'s code
//!   door, and any Fray invite door, seat only a persona in the host's book (the play rule and
//!   household approval: `online_admission::counts_in`). The LAN door keeps today's rule (a
//!   signed-in player) where `LanPlay` is allowed and seats nobody where it is not.
//! - **The joiner's arms** ([`verdict`], one [`Arm`] per way into somebody else's world, and the two
//!   host actions and the invite re-mint). Every arm first asks the limits "play in other people's
//!   worlds" / "host for others". An online contact or invite join goes ahead only when the host
//!   persona it verified is in the joiner's book, on every machine, and (at `Ready`, [`at_ready`])
//!   is the persona the player chose to call. A pinned dedicated server, and a join continued to a
//!   new host after a world handover, are book-checked only for a player who is not an admin on a
//!   machine that has one, and keep today's rule elsewhere (decisions D-G3a-3 and D-G3a-4). A join
//!   with no proven host (a room code, an unpinned address, a Keep) is refused for that same
//!   player, and unchanged elsewhere. "Games on this network" is refused where `LanPlay` is off.
//!
//! Every answer is read from the household files at the question ([`Here::now`], and
//! [`HostDoors::admits`] opens the store per join): nothing is cached at a join or a start.
#![cfg(not(target_arch = "wasm32"))]

use nostr::PublicKey;

use crate::admin::{AdminPaths, Household, HouseholdStore};
use crate::capability::{self, Capability, Limit, PlayerRef, PolicyCtx};
use crate::contacts::Contact;
use crate::online_admission::{admits_play, counts_in, Approvals};

/// A join with no proven host, for a player who is not an admin on a machine that has one; and
/// "Games on this network" where `LanPlay` is off (S10 decision 16).
pub const NEEDS_TURN_ON: &str = "An admin of this computer needs to turn this on";
/// A verified host persona that is not in the joiner's book.
pub const HOST_NOT_A_FRIEND: &str = "You can join this world once its host is one of your friends.";
/// The limit "play in other people's worlds".
pub const NO_PLAY_ELSEWHERE: &str = "An admin of this computer has turned off playing in other people's worlds.";
/// The limit "host for others".
pub const NO_HOSTING: &str = "An admin of this computer has turned off hosting for others.";
/// The limit "send Plans out to files".
pub const NO_PLANS_OUT: &str = "An admin of this computer has turned off sending Plans out to files.";
/// A contact join answered by a persona that is not the contact the player called (a sibling
/// signed in on the friend's shared computer).
pub const NOT_WHO_YOU_CALLED: &str = "Someone else answered on your friend's computer, so you didn't join.";
/// What a joiner a door turned away is told. One sentence for every door, so it says nothing
/// about the host's household or book.
pub const DOOR_SHUT: &str = "The host hasn't let you into this world.";

// ─── The host's doors ───────────────────────────────────────────────────────

/// The Fray door a joiner came in by (`HostEvent::PeerJoined`'s `admitted_by`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    /// The room code.
    Code,
    /// The LAN beacon's token, on a joiner's own LAN join.
    Lan,
    /// A Fray invite.
    Invite,
    /// The LAN token proved over a path that is not a person's own LAN join (a Bluetooth link, a
    /// session-bound reconnect). The engine uses neither today; it takes the book rule.
    Other,
}

impl Door {
    pub fn of(admission: decented_net::Admission) -> Door {
        match admission {
            decented_net::Admission::Code => Door::Code,
            decented_net::Admission::Lan => Door::Lan,
            decented_net::Admission::Invite(_) => Door::Invite,
            decented_net::Admission::Other => Door::Other,
        }
    }
}

/// Whether `persona`, verified, may be seated through `door`: the code and invite doors (and
/// `Other`) seat only a persona in the host's `book` (with the host's household `approvals`); the
/// LAN door seats a signed-in player where `lan_play` is allowed and nobody where it is not.
pub fn door_admits(door: Door, persona: &[u8; 32], book: &[Contact], approvals: &Approvals, lan_play: bool) -> bool {
    match door {
        Door::Code | Door::Invite | Door::Other => counts_in(book, persona, approvals),
        Door::Lan => lan_play,
    }
}

type HostFn = Box<dyn Fn() -> Option<[u8; 32]> + Send>;
type BookFn = Box<dyn Fn() -> Vec<Contact> + Send>;

/// What a Fray host reads at each join: the household, who is hosting (the persona whose book it
/// is) and that persona's book.
pub struct HostDoors {
    admin: AdminPaths,
    host: HostFn,
    book: BookFn,
}

impl HostDoors {
    /// This machine: the household files, the persona signed in now and their book.
    pub fn for_this_machine() -> HostDoors {
        HostDoors {
            admin: AdminPaths::for_this_machine(),
            host: Box::new(|| crate::save::current_owner_pubkey().and_then(|hex| hex_key(&hex))),
            book: Box::new(crate::contacts::load_local_book),
        }
    }

    /// A household at `admin`, hosted by whoever `host` says, with `book` (tests).
    #[cfg(test)]
    pub fn at(
        admin: AdminPaths,
        host: Option<[u8; 32]>,
        book: std::sync::Arc<std::sync::Mutex<Vec<Contact>>>,
    ) -> HostDoors {
        HostDoors { admin, host: Box::new(move || host), book: Box::new(move || book.lock().unwrap().clone()) }
    }

    /// Whether a join that verified as `persona` (`None`: a guest) through `door` (`None`: a
    /// connection with no door, which a Fray host never seats) may be seated. Read from the files
    /// now.
    pub fn admits(&self, door: Option<Door>, persona: Option<&[u8; 32]>, now: u64) -> Result<(), &'static str> {
        let (Some(door), Some(persona)) = (door, persona) else {
            return Err(DOOR_SHUT);
        };
        let mut store = HouseholdStore::open(self.admin.clone());
        let h = store.household();
        let host = (self.host)().and_then(|b| PublicKey::from_slice(&b).ok());
        let approvals = crate::persona_gate::approvals_for(h, host.as_ref());
        let host_ref = host.map_or(PlayerRef::NoPersona, PlayerRef::Persona);
        let lan_play = capability::can(
            &host_ref,
            Capability::LanPlay,
            &PolicyCtx { household: h, now, operator_allows: true },
        );
        let book = if door == Door::Lan { Vec::new() } else { (self.book)() };
        if door_admits(door, persona, &book, &approvals, lan_play) {
            Ok(())
        } else {
            Err(DOOR_SHUT)
        }
    }
}

fn hex_key(hex: &str) -> Option<[u8; 32]> {
    hex::decode(hex).ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
}

// ─── The joiner's arms ──────────────────────────────────────────────────────

/// One way into somebody else's world, or a way of letting others into this one. Exhaustive: an
/// arm added later has no verdict until it is named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    /// "Host Game" (Fray): a room code and the LAN beacon.
    HostGame,
    /// Hosting online by contact.
    HostOnline,
    /// A fresh invite link for an online world already hosted.
    Reinvite,
    /// A room code typed into Join Game.
    RoomCode,
    /// A room picked from "Games on this network".
    LanRoom,
    /// A Keep link or a row of My Keeps.
    Keep,
    /// A dedicated server by address, with no operator pinned.
    UnpinnedAddress,
    /// A dedicated server whose operator the joiner pinned (`#op=`, `axenstax://<npub>`): the
    /// server's identity proof must chain to this persona, or the join is refused. Book-checked
    /// only for a player who is not an admin on a machine that has one (D-G3a-3).
    PinnedServer { operator: [u8; 32] },
    /// An online contact or invite join: at its start the persona the contact row or invite
    /// names, at `Ready` the persona the join verified.
    OnlineHost { host: [u8; 32] },
    /// An invite join continued to the world's new host after a world handover, at `Ready`: the
    /// joiner did not pick this host, so it is book-checked only for a player who is not an admin
    /// on a machine that has one (D-G3a-4).
    ContinuedHost { host: [u8; 32] },
}

impl Arm {
    /// A server join pinned to `operator_npub`. A pin that is not an npub pins nobody (its proof
    /// cannot chain to it either), so it is asked as an unpinned address.
    pub fn pinned(operator_npub: &str) -> Arm {
        match PublicKey::parse(operator_npub) {
            Ok(pk) => Arm::PinnedServer { operator: pk.to_bytes() },
            Err(_) => Arm::UnpinnedAddress,
        }
    }
}

/// What an arm is asked against: the household, who is asking, and their book.
#[derive(Clone, Debug)]
pub struct Here {
    household: Household,
    me: PlayerRef,
    book: Vec<Contact>,
    approvals: Approvals,
    now: u64,
    /// The sign-in generation this was asked under (review fix D-R13).
    generation: u64,
}

impl Here {
    /// This machine now: the household files, the persona signed in and their book. The sign-in
    /// generation is read first, so a seat that changes while the rest is read counts as changed.
    pub fn now() -> Here {
        let generation = crate::signet::native_signer::generation();
        Here::now_with_book(generation, crate::contacts::load_local_book())
    }

    /// [`Here::now`] with the book already read (`book`, the current persona's, read after the sign-in
    /// `generation` was), so a caller that also needs the blocks reads the book once.
    pub fn now_with_book(generation: u64, book: Vec<Contact>) -> Here {
        let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
        let household = store.household().clone();
        let me = crate::save::current_owner_pubkey().and_then(|hex| PublicKey::from_hex(&hex).ok());
        Here::of(household, me, book, crate::keeps::unix_now()).at_generation(generation)
    }

    /// `household`, asked by `me` (`None`: signed out) whose book is `book`.
    pub fn of(household: Household, me: Option<PublicKey>, book: Vec<Contact>, now: u64) -> Here {
        let approvals = crate::persona_gate::approvals_for(&household, me.as_ref());
        let me = me.map_or(PlayerRef::NoPersona, PlayerRef::Persona);
        Here { household, me, book, approvals, now, generation: 0 }
    }

    /// The same, asked under sign-in `generation`.
    pub fn at_generation(mut self, generation: u64) -> Here {
        self.generation = generation;
        self
    }

    /// The sign-in generation this was asked under.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn is_admin(&self) -> bool {
        match self.me {
            PlayerRef::Persona(pk) => self.household.is_admin(&pk),
            PlayerRef::NoPersona => false,
        }
    }

    /// A player who is not an admin, on a machine that has one (signed out counts as not an
    /// admin; an unreadable membership has an admin and nobody who is one).
    fn household_applies(&self) -> bool {
        self.household.has_admin() && !self.is_admin()
    }
}

/// The answer for `arm`: `Ok` goes ahead; `Err` is the sentence the player is shown.
pub fn verdict(arm: Arm, here: &Here) -> Result<(), &'static str> {
    let h = &here.household;
    let hosting = matches!(arm, Arm::HostGame | Arm::HostOnline | Arm::Reinvite);
    let (limit, limited) =
        if hosting { (Limit::HostForOthers, NO_HOSTING) } else { (Limit::PlayOthersWorlds, NO_PLAY_ELSEWHERE) };
    if !capability::allowed(h, &here.me, limit) {
        return Err(limited);
    }
    match arm {
        Arm::HostGame | Arm::HostOnline | Arm::Reinvite => Ok(()),
        Arm::LanRoom => {
            let ctx = PolicyCtx { household: h, now: here.now, operator_allows: true };
            if capability::can(&here.me, Capability::LanPlay, &ctx) {
                Ok(())
            } else {
                Err(NEEDS_TURN_ON)
            }
        }
        Arm::RoomCode | Arm::Keep | Arm::UnpinnedAddress => {
            if here.household_applies() {
                Err(NEEDS_TURN_ON)
            } else {
                Ok(())
            }
        }
        Arm::OnlineHost { host } => in_my_book(here, &host),
        Arm::PinnedServer { operator } => in_the_households_book(here, &operator),
        Arm::ContinuedHost { host } => in_the_households_book(here, &host),
    }
}

/// [`in_my_book`] for a player who is not an admin on a machine that has one; today's rule
/// (go ahead) elsewhere.
fn in_the_households_book(here: &Here, host: &[u8; 32]) -> Result<(), &'static str> {
    if here.household_applies() {
        in_my_book(here, host)
    } else {
        Ok(())
    }
}

/// The answer at an online join's `Ready`, read again from the files then (a revoke while the
/// join was connecting counts): `chosen` is the persona the player called (the contact row's, or
/// the invite's host), `verified` the persona the host's answer proved, `continued` whether the
/// join followed the invite to a new host after a world handover (`OnlineJoin::continuation`).
/// A verified host that is not the chosen one is refused (a sibling answering on a shared
/// computer), unless a handover moved the world to it.
pub fn at_ready(chosen: Option<[u8; 32]>, verified: [u8; 32], continued: bool, here: &Here) -> Result<(), &'static str> {
    let arm = if chosen == Some(verified) {
        Arm::OnlineHost { host: verified }
    } else if continued {
        Arm::ContinuedHost { host: verified }
    } else {
        return Err(NOT_WHO_YOU_CALLED);
    };
    verdict(arm, here)
}

/// A verified host persona must be in the joiner's book (for a player who is not an admin,
/// approved).
fn in_my_book(here: &Here, host: &[u8; 32]) -> Result<(), &'static str> {
    if counts_in(&here.book, host, &here.approvals) {
        return Ok(());
    }
    let a_friend = crate::contacts::find(&here.book, host).is_some_and(|c| admits_play(c.tier));
    Err(if a_friend { crate::persona_gate::CONTACT_NEEDS_YES } else { HOST_NOT_A_FRIEND })
}

/// [`verdict`] on this machine now. What every arm in the game loop calls. A join that goes ahead
/// keeps its arm itself (the pending join, then the world it joined: S10a review fix D-R3), so
/// the household watch can ask it again and a failed or cancelled join takes it with it.
pub fn gate(arm: Arm) -> Result<(), &'static str> {
    verdict(arm, &Here::now())
}

/// [`gate`], answered with the sign-in generation it was asked under (review fix D-R13): a join
/// that goes ahead keeps it with its arm, and is stopped wherever it finds the generation moved on.
pub fn checked(arm: Arm) -> Result<u64, &'static str> {
    let here = Here::now();
    verdict(arm, &here).map(|()| here.generation)
}

/// [`at_ready`] on this machine now. What the game loop's `JoinStep::Ready` calls. A join that goes
/// ahead is answered with the arm it was let in by (the verified host, or the continued one), for
/// the world it joins to keep.
pub fn ready_gate(chosen: Option<[u8; 32]>, verified: [u8; 32], continued: bool) -> Result<Arm, &'static str> {
    at_ready(chosen, verified, continued, &Here::now()).map(|()| {
        if chosen == Some(verified) {
            Arm::OnlineHost { host: verified }
        } else {
            Arm::ContinuedHost { host: verified }
        }
    })
}

// ─── A Gate crossing (Tier 3 S12a, D1) ──────────────────────────────────────

/// The limit "railway travel", at a Gate crossing (Tier 3 S12a D10).
pub const NO_RAILWAY: &str = "Railway travel is switched off on this computer.";

/// Tier 3 S12a (D1) — whether this player may ride a line to `host`: the ordinary contact join's verdict
/// ([`Arm::OnlineHost`]: "play in other people's worlds", and `host` in this player's book, approved where it
/// applies), and the limit "railway travel" for the same household and player. Asked when the departing
/// host's lamp is drawn and at departure; at `Ready` by [`crossing_at_ready`]. The arm the visit keeps is the
/// plain [`Arm::OnlineHost`]: railway travel turned off later never ends the visit (nor its ride home).
pub fn crossing_verdict(host: &[u8; 32], here: &Here) -> Result<(), &'static str> {
    verdict(Arm::OnlineHost { host: *host }, here)?;
    if capability::allowed(&here.household, &here.me, Limit::Railway) {
        Ok(())
    } else {
        Err(NO_RAILWAY)
    }
}

/// Tier 3 S12a (D1 c) — a Gate crossing at `Ready`, read again from the files then: the sign-in it was
/// checked under (`checked`) must still be the one here, the host the answer verified must be the persona the
/// line names (a crossing is never a handover, so there is no continued-host exception), and
/// [`crossing_verdict`] must hold for it, with Signet's blocks as departure reads them
/// ([`signet_lets_through`]; S11b, S12a-05).
pub fn crossing_at_ready(
    checked: u64,
    named: [u8; 32],
    verified: [u8; 32],
    here: &Here,
    blocks: &crate::contacts::SignetBlocks,
) -> Result<Arm, &'static str> {
    if checked != here.generation {
        return Err(SIGN_IN_CHANGED);
    }
    if named != verified {
        return Err(NOT_WHO_YOU_CALLED);
    }
    crossing_verdict(&verified, here)?;
    signet_lets_through(blocks, &verified)?;
    Ok(Arm::OnlineHost { host: verified })
}

/// Tier 3 S12a (R-J1b-2) — Signet's blocks for a crossing to `host`, at departure and at `Ready` alike: a
/// block naming `host` refuses, and so do unreadable blocks (fail closed: a row only in the mirror, a visited
/// host, must not pass while Signet cannot be read). The line is the book's own refusal.
pub fn signet_lets_through(blocks: &crate::contacts::SignetBlocks, host: &[u8; 32]) -> Result<(), &'static str> {
    let blocked = match blocks {
        crate::contacts::SignetBlocks::Known(list) => list.contains(host),
        crate::contacts::SignetBlocks::Unreadable => true,
    };
    if blocked {
        Err(HOST_NOT_A_FRIEND)
    } else {
        Ok(())
    }
}

/// [`crossing_at_ready`] on this machine now: the sign-in generation read first, then the book and Signet's
/// blocks together (`contacts::load_local_book_with_blocks`), as the departing host's lamp reads them.
pub fn crossing_at_ready_now(checked: u64, named: [u8; 32], verified: [u8; 32]) -> Result<Arm, &'static str> {
    let generation = crate::signet::native_signer::generation();
    let (book, blocks) = crate::contacts::load_local_book_with_blocks();
    crossing_at_ready(checked, named, verified, &Here::now_with_book(generation, book), &blocks)
}

// ─── Live revocation (D-G2b-5, Tier 3 S10a G3b-1) ───────────────────────────

/// What a player whose visit a grown-up's change ended is told (D-G2b-5, verbatim).
pub const VISIT_ENDED: &str = "A grown-up on this computer changed who you can play with.";

/// What a player is told when a join, a visit or an online preparation stops because the sign-in
/// changed after it was checked (a sign-out, a new pairing, a restore: review fix D-R13).
pub const SIGN_IN_CHANGED: &str = "The sign-in on this computer changed, so that stopped. Try again.";

impl Here {
    /// The persona this is asked by, as raw bytes (`None`: signed out).
    pub fn persona(&self) -> Option<[u8; 32]> {
        match self.me {
            PlayerRef::Persona(pk) => Some(pk.to_bytes()),
            PlayerRef::NoPersona => None,
        }
    }
}

/// Whether a visit, or a join still connecting, must end now. `arm` is the one the visit or join
/// keeps, and `checked` the sign-in generation it was checked under; `owner_left` says the
/// household watch has just signed its owner out (or another persona is signed in than the one
/// that started it).
///
/// - The owner left: it ends, whatever the computer lets a signed-out seat do (review fix D-R5;
///   the server still knows the persona that was let in).
/// - The sign-in changed since it was checked (review fix D-R13): it ends, even when the same
///   persona is back.
/// - No arm: it ends. Every join in the game keeps one; a world with none was let in by nothing
///   the household can ask again.
/// - Otherwise its arm is asked again against the household as it stands (the player's own
///   permission to play elsewhere, and the host it is visiting).
pub fn visit_refused(arm: Option<Arm>, checked: u64, owner_left: bool, here: &Here) -> Option<&'static str> {
    if owner_left {
        return Some(VISIT_ENDED);
    }
    if checked != here.generation {
        return Some(SIGN_IN_CHANGED);
    }
    match arm {
        None => Some(VISIT_ENDED),
        Some(arm) => verdict(arm, here).err().map(|_| VISIT_ENDED),
    }
}

/// Whether an online host still preparing must stop, or a prepared one must not start (review fix
/// D-R4). `owner_left`: the persona that started it is no longer the one signed in. Otherwise
/// "host for others" is asked again, and its own sentence is the answer.
pub fn host_prep_refused(owner_left: bool, here: &Here) -> Option<&'static str> {
    if owner_left {
        return Some(HOSTING_ENDED);
    }
    verdict(Arm::HostOnline, here).err()
}

/// What a host whose world a grown-up's change closed to visitors is told.
pub const HOSTING_ENDED: &str =
    "A grown-up on this computer changed who you can play with, so your world is closed to visitors.";

/// What a joiner is told when the world it is in closes because the host's household changed who
/// the host may play with (Tier 3 S10a G4a; sent with the release, `HostedServer::close_to_joiners`).
pub const WORLD_CLOSED: &str = "This world was closed by its host's household.";

/// Whether a world this player hosts for others must close to joiners now: "host for others" asked
/// again, and the owner's permission to play here (`owner_signed_out`: the household watch has
/// just signed the host out). `online` is hosting by contact; otherwise "Host Game".
pub fn hosting_refused(online: bool, owner_signed_out: bool, here: &Here) -> Option<&'static str> {
    if owner_signed_out {
        return Some(HOSTING_ENDED);
    }
    verdict(if online { Arm::HostOnline } else { Arm::HostGame }, here).err().map(|_| HOSTING_ENDED)
}

/// The limit "send Plans out to files", for whoever is signed in on `household`: a world file
/// carries the world's Plans, so its export is a Plans-out path.
pub fn plans_out(household: &Household, me: Option<PublicKey>) -> Result<(), &'static str> {
    let me = me.map_or(PlayerRef::NoPersona, PlayerRef::Persona);
    if capability::allowed(household, &me, Limit::PlansOut) {
        Ok(())
    } else {
        Err(NO_PLANS_OUT)
    }
}

/// [`plans_out`] on this machine now.
pub fn plans_out_now() -> Result<(), &'static str> {
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    let me = crate::save::current_owner_pubkey().and_then(|hex| PublicKey::from_hex(&hex).ok());
    plans_out(store.household(), me)
}

#[cfg(test)]
#[path = "join_rules_tests.rs"]
pub(crate) mod tests;
