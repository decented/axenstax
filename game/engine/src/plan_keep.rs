//! Tier 3 S6a (decisions 2 to 4) — the world keeps a washed copy of the Plan behind every plaque it
//! installs.
//!
//! [`PlanKeep`] is world state (`World::plan_keep`): each kept body by its own marker as its **deflated store
//! encoding** (bincode as `plan_store` writes it, then raw deflate, `flate2`), one per distinct marker, and for
//! each plaque cell the marker of the body its build used. Bodies stay deflated in memory; one is inflated
//! (bounded) and decoded only when it is used (`plan_copy::body_for`).
//!
//! **Roles** (decision 2), fixed when a world is entered: [`KeepRole::Keeps`] (the default: standalone,
//! `--solo-hosted`, a lending host, a dedicated server with or without `--no-lend`); [`KeepRole::Off`] (a
//! joined client's world: nothing is bound, both maps stay empty); [`KeepRole::Asleep`] (both worlds of a
//! two-world `--no-lend` host: what the keep holds is carried, nothing is bound or retired, and plaque rows
//! behave exactly as they did before S6a). Set by `GameState::apply_world_rules` (and again when a hosted
//! server is attached) for a client's world, and by `HostedServer::start_inner` for an owning server with
//! local seats. `World::clear` empties the maps and keeps the role.
//!
//! **Binding** (decision 3): where a plaque is installed, its cell's binding is replaced by the new build's
//! ([`install_built`], [`install_village`]), whatever was bound there before. A bind always writes the bytes
//! it has just made, over whatever was stored under that marker.
//!
//! **Retiring** (decision 4): a binding never outlives its plaque block. `World::set_block` retires a cell
//! ([`retire_cell`]: binding, lineage row and generated flag) whenever a plaque block leaves it or arrives at
//! it, and [`sweep`], each machine step, drops a binding or row whose loaded cell holds no plaque. A body no
//! binding names is dropped at once.

use crate::plan::PlanData;
use crate::world::World;
use std::collections::BTreeMap;

/// A world cell.
pub type Cell = (i32, i32, i32);

/// Decision 2 — whose world keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeepRole {
    /// The world binds, retires and sweeps.
    #[default]
    Keeps,
    /// A joined client's world: nothing is bound and both maps stay empty.
    Off,
    /// A two-world `--no-lend` host's worlds: carried, never changed (BRIDGE, gone with the flag).
    Asleep,
}

/// The binding of one plaque cell: the marker of the body its build used, and whether a village installed
/// it (restores the cell's `procgen_plaque_sources` flag on load).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaquePlan {
    pub marker: [u8; 32],
    pub generated: bool,
}

/// Decision 2 — the kept bodies and the plaque bindings.
#[derive(Clone, Debug, Default)]
pub struct PlanKeep {
    bodies: BTreeMap<[u8; 32], Box<[u8]>>,
    plaques: BTreeMap<Cell, PlaquePlan>,
    role: KeepRole,
}

impl PlanKeep {
    pub fn role(&self) -> KeepRole {
        self.role
    }

    pub fn set_role(&mut self, role: KeepRole) {
        self.role = role;
    }

    /// Does this world bind, retire and sweep?
    pub fn keeps(&self) -> bool {
        self.role == KeepRole::Keeps
    }

    /// Forget every body and binding (a world reset or change); the role stays (it is the session's).
    pub fn clear(&mut self) {
        self.bodies.clear();
        self.plaques.clear();
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "the keep's save (S6a step F2)"))]
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.plaques.is_empty()
    }

    /// The binding at `cell`.
    pub fn binding(&self, cell: Cell) -> Option<PlaquePlan> {
        self.plaques.get(&cell).copied()
    }

    /// The stored (deflated) bytes under `marker`.
    pub fn stored(&self, marker: &[u8; 32]) -> Option<&[u8]> {
        self.bodies.get(marker).map(|b| &b[..])
    }

    /// Every binding, by cell.
    #[cfg_attr(not(test), expect(dead_code, reason = "the keep's save (S6a step F2)"))]
    pub fn bindings(&self) -> impl Iterator<Item = (Cell, PlaquePlan)> + '_ {
        self.plaques.iter().map(|(&c, &p)| (c, p))
    }

    /// Every stored body, by marker.
    #[cfg_attr(not(test), expect(dead_code, reason = "the keep's save (S6a step F2)"))]
    pub fn bodies(&self) -> impl Iterator<Item = ([u8; 32], &[u8])> + '_ {
        self.bodies.iter().map(|(&m, b)| (m, &b[..]))
    }

    /// Write `bytes` under `marker`, whatever was stored there, without binding anything. For the restore
    /// (S6a F2) and for tests that spoil a stored body.
    #[cfg_attr(not(test), expect(dead_code, reason = "the keep's restore (S6a step F2)"))]
    pub(crate) fn store_raw(&mut self, marker: [u8; 32], bytes: Box<[u8]>) {
        self.bodies.insert(marker, bytes);
    }

    /// Point `cell` at `marker` without touching the bodies. For the restore (S6a F2) and for tests.
    #[cfg_attr(not(test), expect(dead_code, reason = "the keep's restore (S6a step F2)"))]
    pub(crate) fn bind_raw(&mut self, cell: Cell, binding: PlaquePlan) {
        self.plaques.insert(cell, binding);
    }

    /// Drop the binding at `cell`, and its body when no other binding names it.
    fn unbind(&mut self, cell: Cell) {
        if let Some(old) = self.plaques.remove(&cell)
            && !self.plaques.values().any(|p| p.marker == old.marker)
        {
            self.bodies.remove(&old.marker);
        }
    }

    /// Bind `cell` to `marker`, storing `bytes` under it (always written: the stored bytes may be damaged).
    fn bind(&mut self, cell: Cell, marker: [u8; 32], bytes: Box<[u8]>, generated: bool) {
        self.unbind(cell);
        self.bodies.insert(marker, bytes);
        self.plaques.insert(cell, PlaquePlan { marker, generated });
    }

    /// Drop the body under `marker` and every binding that names it (a stored body that failed its checks
    /// when used, decision 2).
    pub(crate) fn drop_body(&mut self, marker: &[u8; 32]) {
        self.bodies.remove(marker);
        self.plaques.retain(|_, p| p.marker != *marker);
    }
}

/// The store encoding of a body: bincode, as `plan_store` writes it.
pub fn encode(body: &PlanData) -> Vec<u8> {
    bincode::serialize(body).expect("PlanData bincode")
}

/// Raw deflate (`flate2`, default level) of `bytes`: what the keep stores.
pub fn deflate(bytes: &[u8]) -> Box<[u8]> {
    use std::io::Write;
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(bytes).expect("deflate into memory");
    enc.finish().expect("deflate into memory").into_boxed_slice()
}

/// Inflate a stored blob under a bound: the inflater is read through `save::read_bounded`, which takes at
/// most `max` bytes and one more, so a blob that would expand past the bound is refused without the
/// expansion ever being held. `None` too when the deflate stream does not end cleanly or anything follows it.
pub fn inflate_bounded(blob: &[u8], max: u64) -> Option<Vec<u8>> {
    let mut decoder = flate2::bufread::DeflateDecoder::new(blob);
    let out = crate::save::read_bounded(&mut decoder, max).ok()?;
    decoder.into_inner().is_empty().then_some(out)
}

/// Bind `cell` to `award` (decision 3): replaces whatever was bound there, and writes `award`'s bytes over
/// whatever was stored under its marker. An `award` that is not keepable binds nothing and still clears the
/// cell's old binding. Only in a keep whose role is [`KeepRole::Keeps`]; returns whether it bound.
pub fn bind(world: &mut World, cell: Cell, award: &PlanData, generated: bool) -> bool {
    if !world.plan_keep.keeps() {
        return false;
    }
    if !crate::plan_wash::is_keepable(award, crate::plan_wash::blocks()) {
        world.plan_keep.unbind(cell);
        return false;
    }
    let marker = crate::plan::marker(award);
    let bytes = crate::plan_wash::shipped_awards().get(&marker).cloned().unwrap_or_else(|| deflate(&encode(award)));
    world.plan_keep.bind(cell, marker, bytes, generated);
    true
}

/// Drop the binding at `cell`, and its body when nothing else binds it. Only in a keep whose role is
/// [`KeepRole::Keeps`].
#[cfg_attr(not(test), expect(dead_code, reason = "decision 4's own rules use retire_cell; kept for the later steps"))]
pub fn unbind(world: &mut World, cell: Cell) {
    if world.plan_keep.keeps() {
        world.plan_keep.unbind(cell);
    }
}

/// Decision 3 — a finished build's plaque was installed at `cell` (`plan::complete_build`, after its row):
/// the cell's binding becomes the build's washed body when that is keepable and none otherwise, and the
/// cell's generated flag is cleared (the plaque is now a player's). Nothing at all in a keep that is not
/// [`KeepRole::Keeps`]: there the row and the flag behave exactly as they did before S6a.
pub fn install_built(world: &mut World, cell: Cell, plan: &PlanData) {
    if !world.plan_keep.keeps() {
        return;
    }
    world.procgen_plaque_sources.remove(&cell);
    bind(world, cell, &crate::plan_wash::washed(plan), false);
}

/// Decision 3 — village generation installed its own plaque for the shipped Plan `plan` at `cell` (after
/// its row and its generated flag): the cell's binding becomes `award_shipped(plan)`, replacing whatever was
/// bound. Nothing in a keep that is not [`KeepRole::Keeps`].
pub fn install_village(world: &mut World, cell: Cell, plan: &PlanData) {
    if !world.plan_keep.keeps() {
        return;
    }
    bind(world, cell, &crate::plan_wash::award_shipped(plan), true);
}

/// Decision 4 (a) — a plaque block left `cell` or arrived at it: its binding, its lineage row and its
/// generated flag go (an unshared body with them). Called from `World::set_block` (and by [`sweep`]) in a
/// keep whose role is [`KeepRole::Keeps`] only.
pub fn retire_cell(world: &mut World, cell: Cell) {
    world.plan_keep.unbind(cell);
    world.architect_plaques.remove(&cell);
    world.procgen_plaque_sources.remove(&cell);
}

/// Decision 4 (b) — the machine step's sweep, in `works::sweep`'s place and manner: a binding, a lineage
/// row or a generated flag whose cell lies in a loaded column and does not hold `ARCHITECT_PLAQUE` is
/// retired ([`retire_cell`]); a cell in an unloaded column is left alone (it reads as air, which is no
/// evidence). Repairs a save cut between the chunks and `world.dat`. Only in a keep whose role is
/// [`KeepRole::Keeps`]. Returns how many cells were retired.
pub fn sweep(world: &mut World) -> usize {
    if !world.plan_keep.keeps() {
        return 0;
    }
    let stale = |world: &World, c: &Cell| {
        world.is_column_present_at(c.0, c.2) && world.get_block(c.0, c.1, c.2) != crate::block::ARCHITECT_PLAQUE
    };
    let mut gone: std::collections::BTreeSet<Cell> =
        world.plan_keep.plaques.keys().filter(|c| stale(world, c)).copied().collect();
    gone.extend(world.architect_plaques.keys().filter(|c| stale(world, c)).copied());
    gone.extend(world.procgen_plaque_sources.iter().filter(|c| stale(world, c)).copied());
    for &c in &gone {
        retire_cell(world, c);
    }
    gone.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bind_replaces_the_cell_and_drops_an_unshared_body() {
        let mut keep = PlanKeep::default();
        keep.bind((0, 0, 0), [1; 32], Box::new([1]), false);
        keep.bind((1, 0, 0), [1; 32], Box::new([1]), false);
        keep.bind((0, 0, 0), [2; 32], Box::new([2]), true);
        assert_eq!(keep.binding((0, 0, 0)), Some(PlaquePlan { marker: [2; 32], generated: true }));
        assert!(keep.stored(&[1; 32]).is_some(), "still bound at (1, 0, 0)");
        keep.unbind((1, 0, 0));
        assert!(keep.stored(&[1; 32]).is_none(), "nothing binds it now");
        keep.bind((0, 0, 0), [2; 32], Box::new([9]), true);
        assert_eq!(keep.stored(&[2; 32]), Some(&[9][..]), "a bind always writes its bytes");
    }

    #[test]
    fn inflating_refuses_a_stream_past_its_bound_or_with_anything_after_it() {
        let bytes = vec![7u8; 5000];
        let blob = deflate(&bytes);
        assert_eq!(inflate_bounded(&blob, 5000).as_deref(), Some(&bytes[..]));
        assert_eq!(inflate_bounded(&blob, 4999), None, "one byte past the bound");
        let mut trailing = blob.to_vec();
        trailing.push(0xAA);
        assert_eq!(inflate_bounded(&trailing, 5000), None, "a byte after the stream");
        // A stream cut short is not refused here; its payload then fails the decode or the marker check
        // (`plan_copy::body_for`).
    }

    #[test]
    fn an_off_or_asleep_keep_binds_nothing() {
        for role in [KeepRole::Off, KeepRole::Asleep] {
            let mut w = World::new();
            w.plan_keep.set_role(role);
            let award = crate::plan_wash::washed(&PlanData::debug_3x3_stone());
            assert!(!bind(&mut w, (0, 64, 0), &award, false), "{role:?}");
            install_built(&mut w, (0, 64, 0), &PlanData::debug_3x3_stone());
            assert!(w.plan_keep.is_empty(), "{role:?}");
        }
    }
}
