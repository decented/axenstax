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
//! it, and [`sweep`], each machine step, drops a binding or row whose loaded cell holds no plaque. A body neither
//! a binding nor a Library's shelf (`works::library_shelf`) names is dropped at once.

use crate::plan::PlanData;
use crate::plan_builds::PlanHash;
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

impl KeepRole {
    /// Decision 2 — a world's keep role from its session kind, as `GameState::fix_keep_role` fixes it at every
    /// world entry and hosted attach: a joined client's world keeps nothing (`Off`); the client world of a
    /// two-world `--no-lend` host sleeps (`Asleep`); every other world keeps, a standalone session in a process
    /// that carries `--no-lend` included. (The Great Works sleep in that process all the same:
    /// `works::save::role`.)
    pub fn for_session(joined: bool, two_world_host: bool) -> KeepRole {
        if joined {
            KeepRole::Off
        } else if two_world_host {
            KeepRole::Asleep
        } else {
            KeepRole::Keeps
        }
    }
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
    /// The Libraries' shelves (Spec W §3.7a). They share these bodies: one stays while a plaque or a shelf names it.
    shelves: crate::works::library_shelf::Shelves,
    role: KeepRole,
    /// What a save held when this world was restored asleep, after the wash at rest: carried, and saved back
    /// (`plan_keep_save::capture`), `None` included: byte for byte when the wash dropped nothing, the washed
    /// field otherwise (`plan_keep_save::restore`). `None` here when the world was not restored asleep.
    carried: Option<Option<crate::plan_keep_save::SavedPlanKeep>>,
    /// The markers whose stored bytes, as they are now, passed the copy check (`plan_copy::checked`), so the
    /// plaque window's quote does not inflate the same body on every frame (review of S6a, finding 5). A
    /// marker leaves it whenever its stored entry is written or removed.
    verified: std::collections::BTreeSet<[u8; 32]>,
    /// Admission's cost of each design examined in this session, by its washed marker ([`cost_of`]); emptied
    /// with the keep when the world is left (decision 5's session cache; review of S6a, finding 9).
    costs: CostCache,
    /// S11b G3b (S11-03) — moves on whenever a body or a binding is written or removed, so a cache of what the
    /// bindings say (the plaque window's count keys) knows when to look again. Runtime only: never saved.
    revision: u64,
}

/// [`PlanKeep::costs`]: interior, because admission reads the world.
#[derive(Default)]
struct CostCache(std::sync::Mutex<std::collections::HashMap<[u8; 32], Cost>>);

impl CostCache {
    fn map(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<[u8; 32], Cost>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Clone for CostCache {
    fn clone(&self) -> Self {
        CostCache(std::sync::Mutex::new(self.map().clone()))
    }
}

impl std::fmt::Debug for CostCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CostCache({} designs)", self.map().len())
    }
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

    /// S11b G3b (S11-03) — the bodies and bindings as they are now: a new value after every change.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Forget every body and binding (a world reset or change); the role stays (it is the session's).
    pub fn clear(&mut self) {
        self.changed();
        self.bodies.clear();
        self.plaques.clear();
        self.shelves = Default::default();
        self.carried = None;
        self.verified.clear();
        self.costs.map().clear();
    }

    /// How many designs admission has costed in this session (tests).
    #[cfg(test)]
    pub(crate) fn cached_costs(&self) -> usize {
        self.costs.map().len()
    }

    /// Have the bytes stored under `marker`, as they are now, passed the copy check?
    pub(crate) fn is_verified(&self, marker: &[u8; 32]) -> bool {
        self.verified.contains(marker)
    }

    /// The bytes stored under `marker` passed the copy check.
    pub(crate) fn set_verified(&mut self, marker: [u8; 32]) {
        if self.bodies.contains_key(&marker) {
            self.verified.insert(marker);
        }
    }

    /// A sleeping world's restore: carry the field `plan_keep_save::restore` hands it (the save's own, or its
    /// wash when the wash dropped something; decision 2, review 2 of S6a).
    pub(crate) fn carry(&mut self, saved: Option<crate::plan_keep_save::SavedPlanKeep>) {
        self.carried = Some(saved);
    }

    /// The field a sleeping world was restored with, if it was.
    pub(crate) fn carried(&self) -> Option<&Option<crate::plan_keep_save::SavedPlanKeep>> {
        self.carried.as_ref()
    }

    #[cfg(test)]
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
    pub fn bindings(&self) -> impl Iterator<Item = (Cell, PlaquePlan)> + '_ {
        self.plaques.iter().map(|(&c, &p)| (c, p))
    }

    /// Every stored body, by marker.
    pub fn bodies(&self) -> impl Iterator<Item = ([u8; 32], &[u8])> + '_ {
        self.bodies.iter().map(|(&m, b)| (m, &b[..]))
    }

    /// Write `bytes` under `marker`, whatever was stored there, without binding anything. For the restore
    /// (`plan_keep_save`) and for tests that spoil a stored body.
    pub(crate) fn store_raw(&mut self, marker: [u8; 32], bytes: Box<[u8]>) {
        self.changed();
        self.verified.remove(&marker);
        self.bodies.insert(marker, bytes);
    }

    /// Point `cell` at `marker` without touching the bodies. For the restore (`plan_keep_save`) and for tests.
    pub(crate) fn bind_raw(&mut self, cell: Cell, binding: PlaquePlan) {
        self.changed();
        self.plaques.insert(cell, binding);
    }

    /// Drop the body under `marker` unless a plaque's binding or a Library's shelf still names it.
    fn drop_unnamed(&mut self, marker: &[u8; 32]) {
        if !self.plaques.values().any(|p| p.marker == *marker) && !self.shelves.names_body(marker) {
            self.bodies.remove(marker);
            self.verified.remove(marker);
        }
    }

    /// Drop the binding at `cell`, and its body when nothing else names it.
    fn unbind(&mut self, cell: Cell) {
        self.changed();
        if let Some(old) = self.plaques.remove(&cell) {
            self.drop_unnamed(&old.marker);
        }
    }

    /// The Libraries' shelves.
    pub(crate) fn shelves(&self) -> &crate::works::library_shelf::Shelves {
        &self.shelves
    }

    /// The Libraries' shelves, for their own rules. A drawing is put on or taken off only through [`Self::shelve`]
    /// and [`Self::unshelve`], which keep its body in step.
    pub(crate) fn shelves_mut(&mut self) -> &mut crate::works::library_shelf::Shelves {
        &mut self.shelves
    }

    /// Put `drawing` on the shelf at `at`, writing `bytes` under the body it names.
    pub(crate) fn shelve(
        &mut self,
        at: crate::works::library_shelf::ShelfAt,
        drawing: crate::works::library_shelf::Drawing,
        bytes: Box<[u8]>,
    ) {
        self.store_raw(drawing.body, bytes);
        self.shelves.put(at, drawing);
    }

    /// Take the drawing of `design` off the shelf at `at`, with its body's bytes; the body goes when nothing else
    /// names it.
    pub(crate) fn unshelve(
        &mut self,
        at: crate::works::library_shelf::ShelfAt,
        design: &[u8; 32],
    ) -> Option<(crate::works::library_shelf::Drawing, Box<[u8]>)> {
        let drawing = self.shelves.remove(at, design)?;
        self.changed();
        let bytes = self.bodies.get(&drawing.body).cloned().unwrap_or_default();
        self.drop_unnamed(&drawing.body);
        Some((drawing, bytes))
    }

    /// Bind `cell` to `marker`, storing `bytes` under it (always written: the stored bytes may be damaged).
    fn bind(&mut self, cell: Cell, marker: [u8; 32], bytes: Box<[u8]>, generated: bool) {
        self.changed();
        self.unbind(cell);
        self.verified.remove(&marker);
        self.bodies.insert(marker, bytes);
        self.plaques.insert(cell, PlaquePlan { marker, generated });
    }

    /// Drop the body under `marker`, every binding and every shelved drawing that names it (a stored body that
    /// failed its checks when used, decision 2).
    pub(crate) fn drop_body(&mut self, marker: &[u8; 32]) {
        self.changed();
        self.bodies.remove(marker);
        self.verified.remove(marker);
        self.plaques.retain(|_, p| p.marker != *marker);
        self.shelves.forget_body(marker);
    }
}

/// S11b, ruling R12 (S6a: a build from a copy counts for the same design) — the key a finished build of `plan`
/// counts under, and the ancestors it credits (`plan_builds::note_completed`, from `plan::complete_build`).
///
/// A Plan whose own link was rebuilt from its design hash (`plan_wash::rebuild_chain`: a plaque copy since
/// S11-03, or a Plan from a file) counts for a design this world keeps behind a plaque whose own link was not
/// rebuilt (the original's): that body's key and its ancestors, as the copy carried them before its chain was
/// rebuilt. The first such body by plaque cell is taken. With none, the Plan's own key and ancestors. Nothing
/// is written into the Plan: its links stay design hashes. Reads every kept body once, so it is asked only
/// when a build finishes (and, cached, by the plaque window).
pub fn counted_as(world: &World, plan: &PlanData) -> (PlanHash, Vec<PlanHash>) {
    let own = (crate::plan_builds::build_key(plan), crate::plan_builds::ancestors_of(plan));
    let design = crate::plan_wash::design_hash(plan);
    let rebuilt = crate::plan_wash::link_hash(&design);
    if own.0 != rebuilt || !world.plan_keep.keeps() {
        return own;
    }
    let mut seen = std::collections::BTreeSet::new();
    for (_, binding) in world.plan_keep.bindings() {
        if !seen.insert(binding.marker) {
            continue;
        }
        let Some(body) = world.plan_keep.stored(&binding.marker).and_then(|b| crate::plan_copy::checked(b, binding.marker)) else {
            continue;
        };
        let key = crate::plan_builds::build_key(&body);
        if key != rebuilt && crate::plan_wash::design_hash(&body) == design {
            return (key, crate::plan_builds::ancestors_of(&body));
        }
    }
    own
}

/// Living world Tier 2 S4; S11b, ruling R12 — the key the build counts on the plaque at `cell` are read under
/// (the plaque window's "built N times"): its lineage row's own (last) link; or, when the body the keep binds
/// there is that row's own Plan, the key a build of it counts under ([`counted_as`]), so the plaque a copy's
/// build left reads the same count as the original plaque.
pub fn plaque_count_key(world: &World, cell: Cell) -> Option<PlanHash> {
    let own = world.architect_plaques.get(&cell)?.chain.last()?.plan_hash;
    let counted = world
        .plan_keep
        .binding(cell)
        .filter(|_| world.plan_keep.keeps())
        .and_then(|b| world.plan_keep.stored(&b.marker).and_then(|blob| crate::plan_copy::checked(blob, b.marker)))
        .filter(|body| crate::plan_builds::build_key(body) == own)
        .map(|body| counted_as(world, &body).0);
    Some(counted.unwrap_or(own))
}

/// S11b G1 (S11-03 / R12) — every key the plaque window at `cell` reads counts under, added together: its
/// [`plaque_count_key`], and, when the keep binds there the row's own body, the key of that body's design
/// (`plan_wash::link_hash` of its design hash), which a design's counts move to when the last plaque of a
/// titled original leaves ([`fold_counts_on_retire`]). Each key once.
pub fn plaque_count_keys(world: &World, cell: Cell) -> Vec<PlanHash> {
    let Some(first) = plaque_count_key(world, cell) else { return Vec::new() };
    let mut keys = vec![first];
    if let Some(body) = bound_own_body(world, cell) {
        for key in [crate::plan_builds::build_key(&body), design_key(&body)] {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

/// The counts the plaque window at `cell` shows: those under each of its [`plaque_count_keys`], added (the
/// window itself caches the keys: `GameState::plaque_count_keys`).
#[cfg(test)]
pub fn plaque_counts(world: &World, cell: Cell) -> Option<crate::plan_builds::PlanCounts> {
    counts_under(world, &plaque_count_keys(world, cell))
}

/// S11b G3b (S11-03) — what [`cached_count_keys`] keeps: the cell, its row's own key, the body bound there and
/// the keep's [`PlanKeep::revision`] when the keys were worked out.
pub type CountKeysStamp = (Cell, PlanHash, Option<[u8; 32]>, u64);

/// S11b, ruling R12; G1 (S11-03) — [`plaque_count_keys`] for the plaque at `cell`, worked out again only when
/// the stamp in `cache` no longer matches (it reads every kept body). S11b G3b (S11-03) — the stamp carries the
/// keep's revision, so an open window follows a change of original (the first original's plaque broken while
/// another stands) instead of reading the first original's key until it is reopened.
pub fn cached_count_keys(cache: &mut Option<(CountKeysStamp, Vec<PlanHash>)>, world: &World, cell: Cell) -> Vec<PlanHash> {
    let Some(own) = world.architect_plaques.get(&cell).and_then(|p| p.chain.last()).map(|l| l.plan_hash) else {
        return Vec::new();
    };
    let stamp = (cell, own, world.plan_keep.binding(cell).map(|b| b.marker), world.plan_keep.revision());
    if let Some((at, keys)) = cache.as_ref()
        && *at == stamp
    {
        return keys.clone();
    }
    let keys = plaque_count_keys(world, cell);
    *cache = Some((stamp, keys.clone()));
    keys
}

/// The counts under `keys`, added (`None` for no key).
pub fn counts_under(world: &World, keys: &[PlanHash]) -> Option<crate::plan_builds::PlanCounts> {
    (!keys.is_empty()).then(|| {
        keys.iter().fold(crate::plan_builds::PlanCounts::default(), |sum, key| {
            let c = world.plan_builds.counts(key);
            crate::plan_builds::PlanCounts { built: sum.built.saturating_add(c.built), built_from: sum.built_from.saturating_add(c.built_from) }
        })
    })
}

/// The key a design's counts are kept under once no plaque of its titled original stands: the link its design
/// hash rebuilds to (a plaque copy's own key).
fn design_key(body: &PlanData) -> PlanHash {
    crate::plan_wash::link_hash(&crate::plan_wash::design_hash(body))
}

/// The body the keep binds at `cell`, checked, when it is the lineage row's own Plan there.
fn bound_own_body(world: &World, cell: Cell) -> Option<PlanData> {
    if !world.plan_keep.keeps() {
        return None;
    }
    let own = world.architect_plaques.get(&cell)?.chain.last()?.plan_hash;
    let b = world.plan_keep.binding(cell)?;
    let body = crate::plan_copy::checked(world.plan_keep.stored(&b.marker)?, b.marker)?;
    (crate::plan_builds::build_key(&body) == own).then_some(body)
}

/// S11b G1 (S11-03 / R12) — the plaque at `cell` is leaving: when it is the last standing plaque whose kept body
/// counts under a titled original's own key (a key other than its design's), that key's counts move to the
/// design's key, so a copy's plaque (which reads the design's key) keeps the design's whole count however many
/// originals stand. Nothing is counted twice: a plaque reads both keys, and the moved row is gone.
fn fold_counts_on_retire(world: &mut World, cell: Cell) {
    let Some(body) = bound_own_body(world, cell) else { return };
    let (own, design) = (crate::plan_builds::build_key(&body), design_key(&body));
    if own == design {
        return;
    }
    let Some(marker) = world.plan_keep.binding(cell).map(|b| b.marker) else { return };
    let another = world.plan_keep.bindings().any(|(c, p)| {
        c != cell
            && (p.marker == marker
                || world
                    .plan_keep
                    .stored(&p.marker)
                    .and_then(|b| crate::plan_copy::checked(b, p.marker))
                    .is_some_and(|b| crate::plan_builds::build_key(&b) == own))
    });
    if !another {
        world.plan_builds.fold(own, design);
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
    #[cfg(test)]
    let out = {
        let max = INFLATE_FOR_TEST.with(|c| c.get().0).map_or(max, |bound| bound.min(max));
        let mut counted = Counted { inner: &mut decoder, read: 0 };
        let out = crate::save::read_bounded(&mut counted, max);
        let read = counted.read;
        INFLATE_FOR_TEST.with(|c| {
            let (bound, n, _) = c.get();
            c.set((bound, n + 1, read));
        });
        out
    };
    #[cfg(not(test))]
    let out = crate::save::read_bounded(&mut decoder, max);
    let out = out.ok()?;
    decoder.into_inner().is_empty().then_some(out)
}

#[cfg(test)]
thread_local! {
    /// [`InflateForTest`]: an injected bound, how many inflations ran, and the bytes the last one read from
    /// the inflater, on the calling thread.
    static INFLATE_FOR_TEST: std::cell::Cell<(Option<u64>, u64, u64)> = const { std::cell::Cell::new((None, 0, 0)) };
}

/// A reader that counts the bytes read through it.
#[cfg(test)]
struct Counted<R> {
    inner: R,
    read: u64,
}

#[cfg(test)]
impl<R: std::io::Read> std::io::Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}

/// A test's view of [`inflate_bounded`] on the calling thread until the guard drops: a smaller bound
/// injected, a count of inflations from zero, and the bytes the last one read from the inflater.
#[cfg(test)]
pub(crate) struct InflateForTest((Option<u64>, u64, u64));

#[cfg(test)]
impl InflateForTest {
    /// Inject `bound` (`u64::MAX` injects none) and count from zero.
    pub(crate) fn set(bound: u64) -> Self {
        InflateForTest(INFLATE_FOR_TEST.with(|c| c.replace((Some(bound), 0, 0))))
    }

    pub(crate) fn inflations() -> u64 {
        INFLATE_FOR_TEST.with(|c| c.get().1)
    }

    pub(crate) fn last_read() -> u64 {
        INFLATE_FOR_TEST.with(|c| c.get().2)
    }
}

#[cfg(test)]
impl Drop for InflateForTest {
    fn drop(&mut self) {
        INFLATE_FOR_TEST.with(|c| c.set(self.0));
    }
}

// ── Admission (decision 5) ──────────────────────────────────────────

/// Decision 5 — the keep's share: the deflated bytes of every kept body and every build under way may come to
/// at most this when a new build starts. Not a promise about the whole `world.dat` (an existing limit, recorded
/// in the known debt).
pub const SHARE_BYTES: u64 = 12 * 1024 * 1024;

/// Why admission refused a build ([`would_fit`]). Each start site maps it to its own error
/// (`plan::BuildStartError`, `builder::CommissionRefusal`) and shows [`KeepRefusal::words`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepRefusal {
    /// The build would take the keep past its share.
    KeepFull,
    /// The design is not keepable by itself, whatever the room (its history has passed 1 MiB).
    DesignTooLong,
}

impl KeepRefusal {
    /// The plan's words for the refusal.
    pub fn words(self) -> &'static str {
        match self {
            KeepRefusal::KeepFull => {
                "This world is keeping as many different designs as it can. Room comes back when a design has no plaque, no build and no place on a shelf."
            }
            KeepRefusal::DesignTooLong => "This design's history is too long to keep, so it cannot be built.",
        }
    }
}

#[cfg(test)]
thread_local! {
    /// A test's share ([`ShareForTest`]), for the calling thread only.
    static SHARE_FOR_TEST: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// A test's share, in place of [`SHARE_BYTES`] on the calling thread until the guard drops.
#[cfg(test)]
pub(crate) struct ShareForTest(Option<u64>);

#[cfg(test)]
impl ShareForTest {
    pub(crate) fn set(bytes: u64) -> Self {
        ShareForTest(SHARE_FOR_TEST.with(|c| c.replace(Some(bytes))))
    }
}

#[cfg(test)]
impl Drop for ShareForTest {
    fn drop(&mut self) {
        SHARE_FOR_TEST.with(|c| c.set(self.0));
    }
}

pub(crate) fn share() -> u64 {
    #[cfg(test)]
    if let Some(bytes) = SHARE_FOR_TEST.with(|c| c.get()) {
        return bytes;
    }
    SHARE_BYTES
}

/// What a build of a Plan will bind ([`cost_of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cost {
    /// The washed body is not sound (in practice a legacy Plan with no cells): the build binds nothing,
    /// counts nothing and is not refused (decision 5).
    Unsound,
    /// A sound award whose store encoding passes 1 MiB: refused [`KeepRefusal::DesignTooLong`]; an anchor
    /// of one (from a save) binds nothing and counts nothing.
    TooLong,
    /// Keepable: its washed marker and the length of the bytes its bind will write ([`bytes_for`]).
    Keeps([u8; 32], u64),
}

/// What a build of `plan` (the Plan an anchor or a commission holds, not yet washed) will bind. Cached by
/// the washed marker in `keep`'s session cache (a pure function of the body that marker names), which is
/// emptied when the world is left.
fn cost_of(keep: &PlanKeep, plan: &PlanData) -> Cost {
    let award = crate::plan_wash::washed(plan);
    let marker = crate::plan::marker(&award);
    let cached = keep.costs.map().get(&marker).copied();
    cached.unwrap_or_else(|| {
        let blocks = crate::plan_wash::blocks();
        let cost = if !crate::plan_wash::is_sound(&award, blocks) {
            Cost::Unsound
        } else if !crate::plan_wash::is_keepable(&award, blocks) {
            Cost::TooLong
        } else {
            Cost::Keeps(marker, bytes_for(&award, &marker).len() as u64)
        };
        keep.costs.map().insert(marker, cost);
        cost
    })
}

/// Every build under way that will bind a body, by its washed marker, with the length its bind will write:
/// every construction anchor in the world, loaded or not, that no Builder was commissioned for, and every
/// commission between Confirm and the end of its build (walking to its site or building; not walking home,
/// not ended). A commissioned anchor counts through its commission only: a Builder builds it, and after a
/// reopen (which carries no Builder) nothing can finish it. A build that will bind nothing counts nothing.
fn under_way(world: &World, ecs: &hecs::World) -> BTreeMap<[u8; 32], u64> {
    let mut out = BTreeMap::new();
    let anchors = world.construction_anchors.values().filter(|a| a.builder_credit.is_none()).map(|a| &a.plan);
    let mut charge = |plan: &PlanData| {
        if let Cost::Keeps(marker, len) = cost_of(&world.plan_keep, plan) {
            out.insert(marker, len);
        }
    };
    for plan in anchors {
        charge(plan);
    }
    for (_, vc) in ecs.query::<&crate::villager::VillagerComponent>().iter() {
        if let Some(c) = vc.commission.as_ref()
            && matches!(c.status, crate::builder::CommissionStatus::PathingToSite | crate::builder::CommissionStatus::Building { .. })
        {
            charge(&c.plan);
        }
    }
    out
}

/// Decision 5 — may a new build of `plan` start? Asked by the two start sites that hold the world and the
/// ECS, before anything is taken (`plan::start_admitted_build`, `builder::confirm_commission_site`). Not
/// asked in a keep that is not [`KeepRole::Keeps`].
///
/// A washed body that is not sound (in practice a legacy Plan with no cells) starts as it did before S6a: it
/// counts nothing and its build binds nothing. A sound one whose store encoding passes 1 MiB is refused
/// [`KeepRefusal::DesignTooLong`]. A keepable one starts when it adds
/// nothing (its marker is already under way, or already kept in bytes no shorter than the engine's own
/// encoding of it), or when the one sum comes to at most the share: over each distinct marker kept or under
/// way (this one included), a marker under way counts the greater of its stored length and the length its
/// bind will write, and a marker only kept counts its stored length. All deflated bytes.
pub fn would_fit(world: &World, ecs: &hecs::World, plan: &PlanData) -> Result<(), KeepRefusal> {
    if !world.plan_keep.keeps() {
        return Ok(());
    }
    let (marker, len) = match cost_of(&world.plan_keep, plan) {
        Cost::Unsound => return Ok(()),
        Cost::TooLong => return Err(KeepRefusal::DesignTooLong),
        Cost::Keeps(marker, len) => (marker, len),
    };
    let mut charged = under_way(world, ecs);
    let stored = |m: &[u8; 32]| world.plan_keep.stored(m).map(|b| b.len() as u64);
    if charged.contains_key(&marker) || stored(&marker).is_some_and(|s| s >= len) {
        return Ok(());
    }
    charged.insert(marker, len);
    let kept_only: u64 =
        world.plan_keep.bodies().filter(|(m, _)| !charged.contains_key(m)).map(|(_, b)| b.len() as u64).sum();
    let under: u64 = charged.iter().map(|(m, &l)| l.max(stored(m).unwrap_or(0))).sum();
    if kept_only + under <= share() { Ok(()) } else { Err(KeepRefusal::KeepFull) }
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
    world.plan_keep.bind(cell, marker, bytes_for(award, &marker), generated);
    true
}

/// The bytes a bind of `award` (whose marker is `marker`) writes: the engine's own deflated store encoding,
/// taken from the shipped set when it is one of those. The one source of those bytes, for [`bind`] and for
/// what admission charges ([`would_fit`]), so the two cannot disagree.
pub(crate) fn bytes_for(award: &PlanData, marker: &[u8; 32]) -> Box<[u8]> {
    crate::plan_wash::shipped_awards().get(marker).cloned().unwrap_or_else(|| deflate(&encode(award)))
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
    fold_counts_on_retire(world, cell);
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
