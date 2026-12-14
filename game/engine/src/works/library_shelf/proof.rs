//! How a Library knows the maker (Spec W §3.7a). The shape is "Show this is mine"'s (`plan_claim`): the authority
//! opens a challenge ([`ask_to_leave`], [`ask_to_take_down`]), the maker's game signs it with the secret kept for
//! the Plan's mark ([`sign`]), and the authority takes the answer once ([`leave`], [`take_down`]). The message has a
//! domain of its own (`plan_mark::SHELF_DOMAIN`), so neither signature passes as the other. It binds the act, the
//! nonce, the mark, the design, this world session, the Place and the persona.
//!
//! A copy does not carry the secret, so its holder cannot leave it. A key proves who captured this Plan, not who
//! thought of the building: never describe it as more.
//!
//! Challenges are runtime only: never saved, and dropped with the world.

use std::collections::BTreeMap;

use super::limits::Leaver;
use super::{Left, Library, ShelfAt, ShelfRefusal, TakenDown};
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_mark::{ShelfAct, ShelfProof};
use crate::plan_tables::DesignHash;
use crate::world::World;

/// The most challenges open at once, one for each persona asking. The oldest goes first.
pub const MAX_OPEN: usize = 64;

/// The open challenges and this world session's id.
#[derive(Clone, Debug, Default)]
pub struct ShelfDesk {
    session: Option<[u8; 32]>,
    /// Oldest first.
    open: BTreeMap<u64, ShelfProof>,
    next: u64,
}

impl ShelfDesk {
    /// The challenge `nonce` opened, taken: a nonce is good for one answer, whatever that answer is.
    fn take(&mut self, nonce: &[u8; 32]) -> Option<ShelfProof> {
        let at = self.open.iter().find(|(_, p)| &p.nonce == nonce).map(|(&at, _)| at)?;
        self.open.remove(&at)
    }

    /// Open a challenge. A persona has one at a time, so nobody can push out another's by asking again and again.
    fn ask(&mut self, mut p: ShelfProof) -> Result<ShelfProof, ShelfRefusal> {
        p.world_session = match self.session {
            Some(s) => s,
            None => *self.session.insert(fresh()?),
        };
        p.nonce = fresh()?;
        self.open.retain(|_, open| open.persona != p.persona);
        self.open.insert(self.next, p);
        self.next += 1;
        while self.open.len() > MAX_OPEN {
            self.open.pop_first();
        }
        Ok(p)
    }

    #[cfg(test)]
    pub(super) fn open_count(&self) -> usize {
        self.open.len()
    }
}

fn fresh() -> Result<[u8; 32], ShelfRefusal> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| ShelfRefusal::NoNonce)?;
    Ok(b)
}

/// The seat's half — sign `p` with the secret `owner`'s persona kept for its mark under `root`. A seat that is
/// signed out keeps no secrets, and a persona signs only its own request.
pub fn sign(root: &std::path::Path, owner: Owner, p: &ShelfProof) -> Result<[u8; 64], ShelfRefusal> {
    let Owner::Persona(persona) = owner else { return Err(ShelfRefusal::NotYours) };
    if persona != p.persona {
        return Err(ShelfRefusal::NotYours);
    }
    let secrets = crate::plan_mark::MarkSecrets::load(&crate::plan_mark::secrets_path(root, &persona));
    let secret = secrets.secret_for(&p.mark).ok_or(ShelfRefusal::NotYours)?;
    crate::plan_mark::sign_shelf(secret, p).map_err(|_| ShelfRefusal::Failed)
}

/// Take the challenge `nonce` opened and check `persona`'s answer to it. Used up whatever happens.
fn answered(
    world: &mut World,
    act: ShelfAct,
    persona: [u8; 32],
    nonce: &[u8; 32],
    sig: &[u8; 64],
) -> Result<ShelfProof, ShelfRefusal> {
    let p = world.plan_keep.shelves_mut().desk.take(nonce).ok_or(ShelfRefusal::Stale)?;
    if p.persona != persona {
        return Err(ShelfRefusal::Stale);
    }
    if p.act != act || !crate::plan_mark::verify_shelf(&p, sig) {
        return Err(ShelfRefusal::Failed);
    }
    Ok(p)
}

/// The authority's first half of leaving `plan` at `library`: every rule but the proof, then a challenge for
/// `persona`, the key the authority verified for the visitor asking. `plan` as [`super::judge`] takes it.
pub fn ask_to_leave(
    world: &mut World,
    ecs: &hecs::World,
    library: &Library,
    plan: &PlanData,
    persona: [u8; 32],
) -> Result<ShelfProof, ShelfRefusal> {
    ask(world, ecs, library, plan, Leaver::Visitor(persona))
}

fn ask(world: &mut World, ecs: &hecs::World, library: &Library, plan: &PlanData, who: Leaver) -> Result<ShelfProof, ShelfRefusal> {
    let persona = who.persona();
    let fit = super::judge(world, ecs, library, plan, who)?;
    let mark = fit.drawing.mark.ok_or(ShelfRefusal::NoMark)?;
    world.plan_keep.shelves_mut().desk.ask(ShelfProof {
        act: ShelfAct::Leave,
        nonce: [0; 32],
        mark,
        design_hash: fit.drawing.design,
        world_session: [0; 32],
        place: library.at.place,
        incarnation: library.at.incarnation,
        persona,
    })
}

/// The authority's second half: check the answer, judge everything again (the place may have gone quiet or the
/// shelf filled since), and hold the drawing back for the save. The caller saves the world now and hands the result
/// to [`super::settle`] or [`super::withdraw`] before anything else runs.
pub fn leave(
    world: &mut World,
    ecs: &hecs::World,
    library: &Library,
    plan: &PlanData,
    persona: [u8; 32],
    nonce: &[u8; 32],
    sig: &[u8; 64],
) -> Result<Left, ShelfRefusal> {
    let p = answered(world, ShelfAct::Leave, persona, nonce, sig)?;
    take_in(world, ecs, library, plan, Leaver::Visitor(persona), &p)
}

/// The half of [`leave`] after the answer `p` has checked out.
fn take_in(
    world: &mut World,
    ecs: &hecs::World,
    library: &Library,
    plan: &PlanData,
    who: Leaver,
    p: &ShelfProof,
) -> Result<Left, ShelfRefusal> {
    let fit = super::judge(world, ecs, library, plan, who)?;
    let asked = ShelfAt { place: p.place, incarnation: p.incarnation };
    if asked != library.at || p.design_hash != fit.drawing.design || Some(p.mark) != fit.drawing.mark {
        return Err(ShelfRefusal::Failed);
    }
    Ok(super::hold_back(world, library.at, fit))
}

/// The authority's first half of a maker taking down a drawing recorded under another of their personas. `None` of
/// the recorded mark (an exported world) leaves nothing to prove, so only the owner can take that one down.
pub fn ask_to_take_down(
    world: &mut World,
    at: ShelfAt,
    design: &DesignHash,
    persona: [u8; 32],
) -> Result<ShelfProof, ShelfRefusal> {
    if !world.plan_keep.keeps() {
        return Err(ShelfRefusal::NotKeptHere);
    }
    let drawing = world.plan_keep.shelves().shelved(at, design).ok_or(ShelfRefusal::NotOnShelf)?;
    let mark = drawing.mark.ok_or(ShelfRefusal::NotAllowed)?;
    world.plan_keep.shelves_mut().desk.ask(ShelfProof {
        act: ShelfAct::TakeDown,
        nonce: [0; 32],
        mark,
        design_hash: *design,
        world_session: [0; 32],
        place: at.place,
        incarnation: at.incarnation,
        persona,
    })
}

/// The authority's second half: the proof checks out, so the drawing comes down as [`super::take_down`] does it.
pub fn take_down(
    world: &mut World,
    persona: [u8; 32],
    nonce: &[u8; 32],
    sig: &[u8; 64],
) -> Result<TakenDown, ShelfRefusal> {
    let p = answered(world, ShelfAct::TakeDown, persona, nonce, sig)?;
    if !world.plan_keep.keeps() {
        return Err(ShelfRefusal::NotKeptHere);
    }
    let at = ShelfAt { place: p.place, incarnation: p.incarnation };
    // The shelf may have changed since it asked: the same drawing must still be there under the same mark.
    let drawing = world.plan_keep.shelves().shelved(at, &p.design_hash).ok_or(ShelfRefusal::NotOnShelf)?;
    if drawing.mark != Some(p.mark) {
        return Err(ShelfRefusal::Failed);
    }
    super::remove(world, at, &p.design_hash)
}

/// A local seat leaving a drawing: the challenge, the seat's signature and the check, in turn (the seat and the
/// authority are one process). The computer is the one that keeps the world, so no half of the shelf binds this seat
/// (`limits::Leaver::Here`). The save and [`super::settle`] are still the caller's.
pub fn leave_as_local_seat(
    world: &mut World,
    ecs: &hecs::World,
    library: &Library,
    root: &std::path::Path,
    owner: Owner,
    plan: &PlanData,
) -> Result<Left, ShelfRefusal> {
    let Owner::Persona(persona) = owner else { return Err(ShelfRefusal::NotYours) };
    let who = Leaver::Here(persona);
    let p = ask(world, ecs, library, plan, who)?;
    match sign(root, owner, &p) {
        Ok(sig) => {
            let p = answered(world, ShelfAct::Leave, persona, &p.nonce, &sig)?;
            take_in(world, ecs, library, plan, who, &p)
        }
        Err(refusal) => {
            // Nothing will answer this challenge.
            world.plan_keep.shelves_mut().desk.take(&p.nonce);
            Err(refusal)
        }
    }
}
