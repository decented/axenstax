//! The world-facing half of standing (Tier 3 spec §7.2): what a cell holds as the deed checks read
//! it, and the hooks the engine's edit paths call so the seen sets stay true. The rules themselves
//! are the pure functions in [`super::standing`]; this file only reads and writes the `World`.
//! Re-exported from `places::standing` (the spec's path for the hooks).

use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::world::World;

use super::standing::{self, CellFacts, Candidate, DeedKind};
use super::state::{Cell, PlaceKey};
use crate::hearth_wire::GuestToken;

/// The deed a block counts for, if it is one a player placed: a crop or a sapling is Tended, any
/// other block Built.
pub fn deed_kind_of_block(id: BlockId) -> DeedKind {
    if crate::growth::is_crop(id) || block::is_sapling_block(id) { DeedKind::Tended } else { DeedKind::Built }
}

/// Tier 3 S3 (T §6.2) — would a block of `block`'s class placed at `cell` cost the placer nothing?
/// `class_of(block)`, then `boons::class_free_at` at the cell's column with the world's turn; false
/// in Creative (which charges nothing anyway), with pace 0 and for a block in no class. The one
/// decision of a placement, made before any taker runs.
///
/// BRIDGE (review of C3): false in a `--no-lend` process, whatever the Place has, so nothing is
/// placed free before hosting or after, by the host's world or the owning server's copy (the two
/// worlds there cannot share a free bit). Delete with `--no-lend`.
///
/// The Creative / pace-0 guard below is an equivalent mutant: `boons::live_place_at` already returns
/// nothing for both, so removing it changes no answer. It stays as the decision's own statement.
pub fn free_here(world: &World, cell: Cell, block: BlockId) -> bool {
    if crate::hosted_server::is_no_lend() || world.pace == 0 || world.places.creative {
        return false;
    }
    super::materials::class_of(block)
        .is_some_and(|class| super::boons::class_free_at(&world.places, world.pace, cell.0, cell.2, class))
}

/// Tier 3 S6a (decision 8) — is a plaque copy taken at the plaque in column `(x, z)` free? In a Creative world
/// always (Creative charges for nothing, whatever the pace and whether or not the process is `--no-lend`);
/// otherwise where Wood is free at the plaque's own cell (not the taker's), asked through the one shared
/// `boons::class_free_at`, which already wants a live Place that has not been removed as well as the Wood
/// latch; never with pace 0 and never in a `--no-lend` process (BRIDGE: that half goes with the flag, as
/// [`free_here`]'s does). Stone or Iron being free does not make a copy free.
pub fn copy_is_free(world: &World, x: i32, z: i32) -> bool {
    world.places.creative
        || (!crate::hosted_server::is_no_lend()
            && world.pace != 0
            && super::boons::class_free_at(&world.places, world.pace, x, z, super::boons::Material::Wood))
}

/// Tier 3 S3 (T §6.2, C3b) — what a Plan build at `anchor` (turned `rotations` quarter turns) costs, cell by
/// cell: the `(block, count)` shopping list of only the cells whose destination is NOT free right now
/// (`free_here` false at that cell for that block). The destination is the one the stamp computes
/// (`plan::tick_build_reporting`): the anchor plus the rotated offset, one above the foundation. It is the
/// one list `plan::start_build` locks from, the material check (`plan::inventory_has_materials`) and the
/// ghost preview's tint read, so a player is asked only for the paid cells. A world in Creative, with no
/// pace or in a `--no-lend` process has no free cell, so it counts every cell as before.
pub fn paid_cells(
    world: &World,
    plan: &crate::plan::PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
) -> ahash::AHashMap<BlockId, u32> {
    paid_cells_for(world, plan, anchor, rotations, crate::plan::PlacementRule::Flat)
}

/// [`paid_cells`] under a placement `rule` (Tier 3 S9-4): under [`crate::plan::PlacementRule::Work`] a cell whose
/// destination already settles as its planned block (`plan::settles_as`, laid by hand) costs nothing either, so the
/// shown quote, the `PriceChanged` compare and the lock of a Great Work's stage build agree.
pub fn paid_cells_for(
    world: &World,
    plan: &crate::plan::PlanData,
    anchor: (i32, i32, i32),
    rotations: u8,
    rule: crate::plan::PlacementRule,
) -> ahash::AHashMap<BlockId, u32> {
    let mut counts = ahash::AHashMap::new();
    for c in crate::plan::rotate_cells(&plan.cells, rotations, plan.width, plan.depth) {
        // Tier 3 S9-1 — a Work Plaque or a Ribbon cell is never stamped (`commons::placement_refused`), so it
        // costs nothing.
        if crate::works::never_an_item(c.block_id) {
            continue;
        }
        let dest = crate::plan::stamp_destination(anchor, &c);
        if rule == crate::plan::PlacementRule::Work && crate::plan::settles_as(world.get_block(dest.0, dest.1, dest.2), c.block_id) {
            continue;
        }
        if !super::free_here(world, dest, c.block_id) {
            *counts.entry(c.block_id).or_insert(0u32) += 1;
        }
    }
    counts
}

/// Tier 3 S3 (T §6.2) — the free half of a local placement (standalone, the lending host's own seats,
/// solo-hosted): `placeable`, the block the hand would put at `cell` when that placement is free, or `None`
/// when it is paid (the caller's takers then run as they always did). Nothing is taken: the one held
/// block is the pattern, so a hand that holds none is never free. Made once, before any taker.
pub fn free_placement(world: &World, placeable: Option<BlockId>, cell: Cell) -> Option<BlockId> {
    placeable.filter(|&b| super::free_here(world, cell, b))
}

/// Is the block at `cell` a free placement (its provenance, read from `World::free_cells`)?
fn cell_is_free(world: &World, cell: Cell) -> bool {
    world.is_free_cell(cell.0, cell.1, cell.2)
}

/// One cell as the day mark reads it (T §7.2): the recorded author of the block there, and the deed
/// its block counts for (a paid, player-placed block, or a crop or sapling). `None` when the cell's
/// column is not held: nothing can be said of it. Reads nothing of the Place table.
pub fn cell_facts(world: &World, cell: Cell) -> Option<CellFacts> {
    if !crate::places_phase::column_loaded(world, cell) {
        return None;
    }
    let id = world.get_block(cell.0, cell.1, cell.2);
    let author = world.author_at(cell.0, cell.1, cell.2).cloned();
    let kind = (id != block::AIR && world.is_placed(cell.0, cell.1, cell.2))
        .then(|| deed_kind_of_block(id))
        .filter(|k| *k == DeedKind::Tended || !cell_is_free(world, cell));
    Some(CellFacts { author, kind })
}


/// Nothing is judged where there is no turn (pace 0) or in Creative (T §7.2), or where no Place stands.
fn off(world: &World) -> bool {
    world.pace == 0 || world.places.creative || world.places.places.is_empty()
}

/// Is standing on: the world has a pace and is not in Creative (the gate every hook here uses)?
/// `true` also needs a Place to exist, since there is nothing to judge otherwise.
pub fn standing_on(world: &World) -> bool {
    !off(world)
}

/// The key of the Place whose footprint holds `cell`, if any.
fn place_key_at(world: &World, cell: Cell) -> Option<PlaceKey> {
    world.places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)).map(|p| p.key)
}

/// A block `key` is recorded as the author of has just been placed or planted at `cell` (T §7.2).
/// Called beside every `World::record_author` call that names its actor (the local placement and
/// planting arms, `apply_edit_world` for a joiner, the Plan stamp), after the author is recorded.
/// `free` is the placement's own free decision (S2 passes `false`; S3 the decision it has just
/// made). Does nothing for a free placement, in Creative, with no pace, outside a standing Place, for
/// the founder or a member, or when the cell does not now read as a paid block (or crop or sapling)
/// recorded under `key`. Otherwise it makes the guest's pending row if it has none and adds the
/// cell to the row's seen set. `name` is the roster name now (only a row it makes takes it).
pub fn note_author(world: &mut World, cell: Cell, key: &AuthorKey, name: &str, free: bool) {
    if world.places.creative {
        // A hand planting or placing in Creative is judged for nothing, but it still changes the cell: it
        // must not revive an unkept seen entry whose block failed since (a crop eaten, say), so the cell
        // is forgotten, as a movement or an operator's command forgets it (a kept mark stays).
        forget_cells(world, &[cell]);
        return;
    }
    if free || off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let Some(facts) = cell_facts(world, cell) else { return };
    let Some(kind) = facts.kind.filter(|_| facts.author.as_ref() == Some(key)) else { return };
    let lived_day = world.use_record.lived_day();
    // `cell_facts` never reads the Place table, so it can come out while the set is pruned.
    let mut places = std::mem::take(&mut world.places);
    if let Some(place) = places.places.get_mut(&pk) {
        let qualifies = |c: Cell| cell_facts(world, c).map(|f| f.qualifies(key, kind));
        standing::note_placed(place, key, name, kind, cell, lived_day, &qualifies);
    }
    world.places = places;
}

/// Is `cell` in `key`'s pending-row seen set as an unkept entry (T §7.2)? That entry exists only
/// because a paid placement or planting of the guest's was seen there (`note_author` runs only for
/// those), so it is the server's record that the cell was paid for. A kept mark, another player's
/// row, no row, a cell outside every Place, and a world with standing off all answer no.
pub fn seen_unkept_by(world: &World, cell: Cell, key: &AuthorKey) -> bool {
    if off(world) {
        return false;
    }
    let Some(pk) = place_key_at(world, cell) else { return false };
    world.places.places.get(&pk).and_then(|p| p.pending.get(key)).is_some_and(|row| {
        row.seen.kind_of(cell).is_some_and(|kind| !row.seen.is_kept(kind, cell))
    })
}

/// An accepted hand edit by `by` is about to change `cell` (T §7.2): just before the change, at
/// every site that applies one, so the cell is read as it stands. Another player's seen set marks
/// it kept if it still qualifies; the guest's own edit takes it out. Not called for a transformation
/// (`use_edits::keeps_author`), which is no clearing.
pub fn note_cleared(world: &mut World, cell: Cell, by: &AuthorKey) {
    if world.places.creative {
        // In Creative nothing is kept and nothing is judged, but the cell changes: it leaves every seen
        // set as an unkept entry (see `note_author`).
        forget_cells(world, &[cell]);
        return;
    }
    if off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let held = world.places.places.get(&pk).is_some_and(|p| p.pending.values().any(|r| r.seen.kind_of(cell).is_some()));
    if !held {
        return;
    }
    let facts = cell_facts(world, cell);
    if let Some(place) = world.places.places.get_mut(&pk) {
        standing::cell_cleared(place, cell, by, facts.as_ref());
    }
}

/// `cells` left the world's hands without an identified actor, or were vacated or filled by a
/// movement (a piston, a fall), a Plan stamp or an operator's region command: they leave every seen
/// set as unkept entries, with no kept credit (T §7.2); a kept mark already made stays and counts
/// once at the next day mark. Only cells actually vacated or filled, never a refused target. It
/// runs in Creative too (invalidation is never harmful: a block moved out and back during a
/// Creative spell must not earn in Survival), unlike `note_author` and `note_cleared`.
pub fn forget_cells(world: &mut World, cells: &[Cell]) {
    if world.places.places.is_empty() {
        return;
    }
    for &cell in cells {
        let Some(pk) = place_key_at(world, cell) else { continue };
        if let Some(place) = world.places.places.get_mut(&pk)
            && !place.pending.is_empty()
        {
            standing::forget_cell(place, cell);
        }
    }
}

/// What a window op really moved into (plus) or out of (minus) a Commons Shelf (T §7.2): the
/// change in the item count of the container, `before` to `after`, as the real container holds it.
/// Zero for any container that is not a Shelf, and for an op that moved nothing or swapped one
/// stack for another of the same size. Saturating at the bounds of an `i32`.
pub fn shelf_delta(
    kind: crate::container_window::ContainerKind,
    before: crate::container_window::ContainerRef<'_>,
    after: crate::container_window::ContainerRef<'_>,
) -> i32 {
    use crate::chest::ChestTier;
    use crate::container_window::ContainerKind;
    if kind != (ContainerKind::Chest { tier: ChestTier::Shelf }) {
        return 0;
    }
    let total = |c: crate::container_window::ContainerRef<'_>| -> i64 {
        (0..c.len()).filter_map(|i| c.get(i)).map(|s| i64::from(s.count)).sum()
    };
    let delta = total(after) - total(before);
    i32::try_from(delta).unwrap_or(if delta < 0 { i32::MIN } else { i32::MAX })
}

/// A body's committed window op has changed what the Commons Shelf at `cell` holds by `delta`
/// items (T §7.2, the Shelf hook): called after the op has committed, by Mirror's `window_ops`,
/// Strict's `strict_container` and the local container window, so every inventory mode and seat
/// type passes it. `key` is the actor's standing key and `name` its roster name now; `day` is
/// `shelf::day_of_tick(tick_counter)`. Does nothing for a delta of 0 (a no-op or refused op
/// counts nothing), with no pace or in Creative, outside a standing Place, or for the founder or a
/// member. Otherwise it makes the guest's row if it has none, closes an older Gave day first, then
/// applies the delta.
pub fn note_shelf_transfer(world: &mut World, cell: Cell, key: &AuthorKey, name: &str, day: u32, delta: i32) {
    if delta == 0 || off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let lived_day = world.use_record.lived_day();
    if let Some(place) = world.places.places.get_mut(&pk) {
        standing::note_gave(place, key, name, day, lived_day, delta);
    }
}

/// A Feast was held at the Feast Table at `cell` (T §7.2): each of `guests`, the holder and every
/// player who received a share, each with its standing key and roster name, gets the Feasted kind
/// on its row in the Place the table stands in, if it is a guest of that Place. Admission is still
/// the day mark's. Does nothing with no pace, in Creative or outside a standing Place.
pub fn note_feast(world: &mut World, cell: Cell, guests: &[(AuthorKey, String)]) {
    if off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let lived_day = world.use_record.lived_day();
    if let Some(place) = world.places.places.get_mut(&pk) {
        for (key, name) in guests {
            standing::note_feasted(place, key, name, lived_day);
        }
    }
}

/// A living body in the world and the name the roster shows for it (T §7.2).
#[derive(Clone, Debug)]
pub struct PresentName {
    pub pos: glam::Vec3,
    pub key: AuthorKey,
    pub name: String,
}

/// At each Places step: the name of every present body with a standing key, written into its member
/// row or pending row in the Place it stands in, when it changed (T §7.2).
pub fn refresh_names(world: &mut World, present: &[PresentName]) {
    // The roster a Plan's stamp reads (`plan::tick_build_reporting`): every present body's name, not
    // only those standing in a Place.
    world.places.roster.set(present.iter().map(|who| (who.key.clone(), standing::clean_name(&who.name))));
    if off(world) {
        return;
    }
    for who in present {
        let cell = (who.pos.x.floor() as i32, who.pos.y.floor() as i32, who.pos.z.floor() as i32);
        let Some(pk) = place_key_at(world, cell) else { continue };
        if let Some(place) = world.places.places.get_mut(&pk)
            && !place.removed()
        {
            standing::refresh_name(place, &who.key, &who.name);
        }
    }
}

/// Who is welcoming (T §7.3): the actor's standing key (`None` for a joiner with no verified key),
/// its eye, and which reach applies: a joiner's is the server's ([`crate::container_window::container_in_server_reach`],
/// with its slack), a local seat's the Hearth window's own ([`crate::container_window::container_in_reach`]).
#[derive(Clone, Debug)]
pub struct Actor {
    pub key: Option<AuthorKey>,
    pub eye: glam::Vec3,
    pub joiner: bool,
}

/// A Welcome was refused, for any reason: the one refusal, whose note is
/// [`super::hearth::TOAST_NO_SUCH_GUEST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeRefused;

/// Welcome the guest `token` names (T §7.3, §7.4): the one decision for every path (a Mirror or a
/// Strict joiner's `ItemAction::Hearth`, a local seat's button). `Err(WelcomeRefused)` is the one refusal, whose
/// note is [`super::hearth::TOAST_NO_SUCH_GUEST`]; it is given unless every one of these holds:
/// - standing is on (a pace, not Creative: the same gate as every hook here);
/// - a standing Place's Hearth stands at `cell`;
/// - the actor's key is a member of that Place (the founder has a member row);
/// - the actor is within reach of the Hearth;
/// - `token` names a guest in [`standing::guests_of`], built now from `candidates`.
///
/// On success `welcomed` is set on the guest's pending row, made if there is none
/// ([`standing::welcome_row`]); a welcome never admits by itself. `today` is the day of the
/// authority's `tick_counter` (`shelf::day_of_tick`).
pub fn welcome(
    world: &mut World,
    cell: [i32; 3],
    actor: &Actor,
    token: GuestToken,
    candidates: &[Candidate],
    today: u32,
) -> Result<(), WelcomeRefused> {
    if off(world) || world.get_block(cell[0], cell[1], cell[2]) != block::HEARTH {
        return Err(WelcomeRefused);
    }
    let in_reach = if actor.joiner {
        crate::container_window::container_in_server_reach(actor.eye, cell)
    } else {
        crate::container_window::container_in_reach(actor.eye, cell)
    };
    if !in_reach {
        return Err(WelcomeRefused);
    }
    let lived_day = world.use_record.lived_day();
    let Some(place) = super::protect::standing_hearth_at(&world.places, (cell[0], cell[1], cell[2])) else { return Err(WelcomeRefused) };
    if !standing::is_member(place, actor.key.as_ref()) {
        return Err(WelcomeRefused);
    }
    let Some(guest) = standing::guests_of(place, candidates).into_iter().find(|g| g.token == token) else { return Err(WelcomeRefused) };
    let pk = place.key;
    let Some(place) = world.places.places.get_mut(&pk) else { return Err(WelcomeRefused) };
    standing::welcome_row(place, &guest.key, &guest.roster_name, today, lived_day);
    Ok(())
}
