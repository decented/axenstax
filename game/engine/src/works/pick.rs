//! Tier 3 S9-3 — choosing a Great Work at a Foundation Stone, and abandoning it (Spec W §3.3, plan §S9-3
//! "works/pick.rs").
//!
//! A pick is made by one of the place's people, at a local seat ([`commit_local`]) or a joined one (the server's
//! `works_view`, so a dedicated server with no local seat can start a Work too). [`pick`] checks the site and inserts the row
//! in one call on one borrow of the world, with the row's whole reservation (`Works::pick`); sets the home credit
//! (`home_as`) to the picking persona when it is proven at a local seat and is the world's owner (or the world has
//! none), never to the saved owner alone and never to a joiner; and records
//! "Chose it" for the participant. [`commit_local`] is the window's way in: it re-reads the Work at the stone
//! inside `persona_bound::commit_at`, so a sign-in change or a row that moved since the window opened refuses.
//!
//! Abandoning: a Work may be dropped by breaking its stone while it is in its first stage and no Build step has
//! finished ([`cancellable`]); after that the break is refused ([`break_refusal`]). However the stone leaves its
//! cell (a break, `/we`, a received change), the row goes with it (`World::set_block` calls [`stone_cleared`]).
//!
//! In a `--no-lend` process the Works sleep (owner call 2, [`asleep`]): no pick, no phase.

use crate::authorship::AuthorKey;
use crate::block::BlockRegistry;
use crate::persona_bound;
use crate::places::state::Cell;
use crate::world::World;

use super::holder::Holder;
use super::keys;
use super::site::{self, SiteRefusal};
use super::state::{SavedWork, WorkKey};
use super::table::Refused;

/// What the stone says in a `--no-lend` process.
pub const ASLEEP_LINE: &str = "Great Works can't be raised while this world is hosted this way.";
/// A break of a stone whose Work is past its first stage.
pub const TOO_FAR_ALONG: &str = "The work is too far along to abandon.";
/// A seat-0 pick whose sign-in changed since its window opened.
pub const SIGNED_IN_AGAIN: &str = "You signed in as someone else. Open it again.";
/// A pick from a window whose Work changed under it (another seat chose one, the stone went).
pub const LOOK_AGAIN: &str = "This stone has changed. Open it again.";

/// Deed kind 0: "Chose it" (plan §5).
pub const DEED_CHOSE: u8 = 0;

/// Are the Great Works asleep in this process (`--no-lend`, owner call 2)?
pub fn asleep() -> bool {
    crate::hosted_server::is_no_lend()
}

/// Who acts: a local seat's raw key (`keys::local`) and its standing key (`AuthorKey::Local(seat)`), or a joiner's
/// verified persona as both (`keys::joiner`, `AuthorKey::Npub`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor {
    pub key: WorkKey,
    pub standing: AuthorKey,
}

impl Actor {
    /// A joiner, as the key the server verified for it. A keyless joiner is nobody.
    pub fn joiner(verified: Option<[u8; 32]>) -> Option<Actor> {
        let key = keys::joiner(verified)?;
        let WorkKey::Npub(npub) = &key else { return None };
        let standing = AuthorKey::Npub(npub.clone());
        Some(Actor { key, standing })
    }

    /// Does the actor sit at this machine? Only then may its persona take the home credit.
    pub const fn at_home(&self) -> bool {
        matches!(self.standing, AuthorKey::Local(_))
    }
}

/// Why a pick was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickRefusal {
    /// A `--no-lend` process.
    Asleep,
    /// No such Work definition.
    Unknown,
    /// The site rule (with its line).
    Site(SiteRefusal),
    /// Field 69 has no room for the row and its reservation.
    NoRoom,
    /// Seat 0's sign-in changed since the window opened.
    SignedIn,
    /// The Work at the stone changed since the window opened.
    LookAgain,
}

impl PickRefusal {
    /// The line the window shows.
    pub const fn line(self) -> &'static str {
        match self {
            PickRefusal::Asleep => ASLEEP_LINE,
            PickRefusal::Unknown => "That Work is not known here.",
            PickRefusal::Site(why) => why.line(),
            PickRefusal::NoRoom => super::table::NO_ROOM_FOR_A_WORK,
            PickRefusal::SignedIn => SIGNED_IN_AGAIN,
            PickRefusal::LookAgain => LOOK_AGAIN,
        }
    }

    /// [`Self::line`] for a pick of Work `id`: a site's refusal says that Work's own measure.
    pub fn line_for(self, id: u8) -> &'static str {
        match self {
            PickRefusal::Site(why) => why.line_for(id),
            why => why.line(),
        }
    }
}

/// What is picked, where, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The Work definition's id.
    pub id: u8,
    /// The Foundation Stone's cell.
    pub stone: Cell,
    /// The world's owner persona as an npub (`keys::owner_npub` of `WorldMeta.owner_pubkey`), if it has one.
    pub owner: Option<String>,
    /// The authority's tick counter.
    pub tick: u64,
    /// The world day (`shelf::day_of_tick`).
    pub day: u32,
}

/// Choose Work `req.id` at the Foundation Stone at `req.stone`, for `actor`. Checks the site and inserts the row in
/// one call: `home_as` is a local actor's own persona when it has one (seat 0, proven at this moment)
/// and the world has no owner or that persona IS the owner, else unbound ([`keys::home_for`]); "Chose it" is
/// recorded once, for the participant. Returns the row's index.
pub fn pick(world: &mut World, registry: &BlockRegistry, actor: &Actor, req: &Request) -> Result<usize, PickRefusal> {
    let Request { id, stone, ref owner, tick, day } = *req;
    if asleep() {
        return Err(PickRefusal::Asleep);
    }
    let def = super::def::work(id).ok_or(PickRefusal::Unknown)?;
    if world.get_block(stone.0, stone.1, stone.2) != crate::block::WORK_STONE {
        return Err(PickRefusal::LookAgain);
    }
    let site = site::check(world, registry, def, stone, &actor.standing).map_err(PickRefusal::Site)?;
    let mut row = SavedWork::chosen(id, site.place, site.incarnation, stone, tick, day);
    // Only a persona proven at this moment binds the home credit, and on an owned world only the owner itself: the
    // saved owner alone binds nothing (owner-path fix; `keys::home_for`).
    // A joiner is its own npub and never the home credit, whoever owns the world.
    row.home_as = keys::home_for(owner.as_deref(), &actor.key).filter(|_| actor.at_home()).map(WorkKey::Npub);
    if let Some(who) = keys::participant(&row, &actor.key) {
        row.deeds.push((DEED_CHOSE, 0, who));
    }
    let at = world.works.pick(row).map_err(|e| match e {
        Refused::NoRoom => PickRefusal::NoRoom,
        // A Work twice in one Place passed the site rule only if the table and the rule disagree: refuse, never save.
        Refused::Invalid(_) => PickRefusal::Site(SiteRefusal::AlreadyRaised),
    })?;
    // S9-4 — its first stage's Build cells are watched from now.
    super::build::reindex(world);
    Ok(at)
}

/// The request the window's pick makes (`GameState::choose_work`): the world's owner persona read from its saved
/// metadata (`save::load_world_meta`, as an npub), the authority's tick and its world day.
pub fn request_for(world_name: &str, id: u8, stone: Cell, tick: u64) -> Request {
    Request { id, stone, owner: saved_owner(world_name), tick, day: crate::shelf::day_of_tick(tick) }
}

/// The world's saved owner persona as an npub (`save::load_world_meta`), if it has one: what `keys::acting` and
/// `keys::home_for` compare a proven persona with. Never bound on its own.
pub fn saved_owner(world_name: &str) -> Option<String> {
    keys::owner_npub(crate::save::load_world_meta(world_name).owner_pubkey.as_deref())
}

/// The window's pick for local seat `seat` (plan §3, F1, F2): inside `persona_bound::commit_at` under the holder's
/// stamp, the key is taken from the binding that commit is handed (never another read), the Work at the stone must
/// still be the one the holder saw (`holder.work` and `rev`), and then [`pick`].
pub fn commit_local(world: &mut World, registry: &BlockRegistry, seat: usize, holder: &Holder, req: &Request) -> Result<usize, PickRefusal> {
    if req.stone != holder.stone {
        return Err(PickRefusal::LookAgain);
    }
    persona_bound::commit_at(seat, holder.stamp, COMMIT_WHAT, |persona| pick_checked(world, registry, seat, holder, req, persona))
        .unwrap_or(Err(PickRefusal::SignedIn))
}

/// [`commit_local`] with seat 0 committing on `publication` (`persona_bound::commit_at_on`, the native body of
/// `commit_at`); every other seat has no persona, as there.
#[cfg(not(target_arch = "wasm32"))]
pub fn commit_local_on(
    publication: &crate::signet::native_signer::Publication,
    world: &mut World,
    registry: &BlockRegistry,
    seat: usize,
    holder: &Holder,
    req: &Request,
) -> Result<usize, PickRefusal> {
    if req.stone != holder.stone {
        return Err(PickRefusal::LookAgain);
    }
    if seat != 0 {
        return pick_checked(world, registry, seat, holder, req, None);
    }
    persona_bound::commit_at_on(publication, holder.stamp, COMMIT_WHAT, |persona| pick_checked(world, registry, seat, holder, req, persona))
        .unwrap_or(Err(PickRefusal::SignedIn))
}

/// What a local pick's commit is named.
const COMMIT_WHAT: &str = "works::pick";

/// Inside the commit: the Work at the stone must still be the holder's, then [`pick`] as seat `seat` with the
/// persona the commit was handed.
fn pick_checked(
    world: &mut World,
    registry: &BlockRegistry,
    seat: usize,
    holder: &Holder,
    req: &Request,
    persona: Option<[u8; 32]>,
) -> Result<usize, PickRefusal> {
    if !holder.sees(world) {
        return Err(PickRefusal::LookAgain);
    }
    let Ok(seat8) = u8::try_from(seat) else { return Err(PickRefusal::LookAgain) };
    let actor = Actor { key: keys::local(seat, persona), standing: AuthorKey::Local(seat8) };
    pick(world, registry, &actor, req)
}

/// Can the Work be abandoned (its stone broken): still in its first stage, no Build step finished.
pub fn cancellable(w: &SavedWork) -> bool {
    w.stage == 0 && w.step == 0 && w.under_way()
}

/// Why the stone at `cell` may not be broken, if it may not: its Work is past its first stage.
pub fn break_refusal(world: &World, cell: Cell) -> Option<&'static str> {
    if world.works.is_empty() {
        return None;
    }
    let at = world.works.at_stone(cell)?;
    (!cancellable(world.works.get(at)?)).then_some(TOO_FAR_ALONG)
}

/// The stone at `cell` left its cell (`World::set_block`, any path): its Work goes with it. A stage build under way
/// (S9-4) is cancelled and its whole lock spilled at its anchor (`works::build::cancel_and_spill`), into nobody's bag.
pub fn stone_cleared(world: &mut World, cell: Cell) {
    if let Some(at) = world.works.at_stone(cell) {
        let gone = world.works.remove(at);
        log::info!("works: the Foundation Stone at {cell:?} went, and its Work with it ({:?})", gone.as_ref().map(|w| w.id));
        if let Some(anchor) = gone.and_then(|w| w.stage_anchor) {
            super::build::cancel_and_spill(world, anchor);
        }
        super::build::reindex(world);
    }
}
