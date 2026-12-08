//! Tier 3 S9-3 — who a Great Works window belongs to, and when it stops being theirs (plan §3 "Local windows and
//! drafts", hazard F1).
//!
//! A [`Holder`] is kept beside a local window (the Foundation Stone window here; the plaque's thanks pick and an
//! armed Ribbon in S9-8). It is taken at the opening from ONE read of the sign-in (`persona_bound::Stamp::at`),
//! carries a per-window `opening` number (a close and a reopen in the same frame is a new holder), the world
//! `visit` (`PlanFiles::visit`, bumped at every world change), and the Work it was opened on with that row's `rev`.
//!
//! Each frame the window is dropped when [`Holder::holds`] says no: the seat's stamp changed (another persona, a
//! sign-out, or the same persona signed in again), the visit changed, the Work row is gone or belongs to another
//! incarnation of the Place, the stone is gone, or the seat died. Every commit compares again ([`Holder::sees`]),
//! inside `persona_bound::commit_at` for seat 0.

use crate::persona_bound::Stamp;
use crate::places::state::{Cell, PlaceKey};
use crate::world::World;

use super::state::WorkKey;

/// The Work a window was opened on: its Place, that Place's incarnation, and the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkRef {
    pub place: PlaceKey,
    pub incarnation: u32,
    pub id: u8,
}

/// Who a local Great Works window belongs to (plan §3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    /// The seat's persona and sign-in at the opening (one read).
    pub stamp: Stamp,
    /// The raw key the seat had at the opening (`keys::local`), for display only: a commit takes its key from the
    /// binding `persona_bound::commit_at` hands it.
    pub key: WorkKey,
    /// This window's opening number.
    pub opening: u64,
    /// The world visit it was opened in.
    pub visit: u64,
    /// The Foundation Stone it was opened at.
    pub stone: Cell,
    /// The Work at the stone at the opening (`None`: none chosen yet).
    pub work: Option<WorkRef>,
    /// That row's runtime revision at the opening.
    pub rev: Option<u32>,
}

/// The Work at `stone` now, with its revision.
fn at_stone(world: &World, stone: Cell) -> Option<(WorkRef, u32)> {
    let at = world.works.at_stone(stone)?;
    let w = world.works.get(at)?;
    Some((WorkRef { place: w.place, incarnation: w.incarnation, id: w.id }, world.works.rev(at)?))
}

impl Holder {
    /// The holder of a window local seat `seat` opens on the stone at `stone`, now: the stamp and key from one
    /// `Stamp::at` read, `opening` the window's number, `visit` the world visit.
    pub fn open(world: &World, seat: usize, stone: Cell, opening: u64, visit: u64) -> Holder {
        Holder::opened_as(world, seat, stone, opening, visit, Stamp::at(seat))
    }

    /// [`Holder::open`] with the stamp read from `publication` (`Stamp::at_on`, the native body of `Stamp::at`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_on(
        publication: &crate::signet::native_signer::Publication,
        world: &World,
        seat: usize,
        stone: Cell,
        opening: u64,
        visit: u64,
    ) -> Holder {
        Holder::opened_as(world, seat, stone, opening, visit, Stamp::at_on(publication, seat))
    }

    fn opened_as(world: &World, seat: usize, stone: Cell, opening: u64, visit: u64, at: (Stamp, Option<[u8; 32]>)) -> Holder {
        let (stamp, persona) = at;
        let now = at_stone(world, stone);
        Holder {
            stamp,
            key: super::keys::local(seat, persona),
            opening,
            visit,
            stone,
            work: now.map(|(w, _)| w),
            rev: now.map(|(_, r)| r),
        }
    }

    /// Is the Work at the stone exactly the one this holder was opened on (the same row and revision, or still
    /// none)? A commit asks this inside its sign-in check.
    pub fn sees(&self, world: &World) -> bool {
        let now = at_stone(world, self.stone);
        now.map(|(w, _)| w) == self.work && now.map(|(_, r)| r) == self.rev
    }

    /// Does the window still belong to seat `seat` this frame (plan §3): the same stamp (one read), the same world
    /// visit, the stone still standing, the Work it was opened on still at it (in the same incarnation), and the
    /// seat alive. A Work chosen at the stone since the opening keeps the window (it is drawn as it stands; a pick
    /// from it is refused by [`Holder::sees`]).
    pub fn holds(&self, world: &World, seat: usize, visit: u64, dead: bool) -> bool {
        if dead || visit != self.visit || Stamp::at(seat).0 != self.stamp {
            return false;
        }
        if world.get_block(self.stone.0, self.stone.1, self.stone.2) != crate::block::WORK_STONE {
            return false;
        }
        match self.work {
            None => true,
            Some(w) => world.works.find(w.place, w.incarnation, w.id).is_some_and(|at| world.works.get(at).is_some_and(|r| r.stone == self.stone)),
        }
    }
}
