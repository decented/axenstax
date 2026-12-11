//! Tier 3 S12a (decisions D4, D13's core, D14, D15) — the world's lines: which Gate Arch names whom.
//!
//! A **line** is one Gate Arch cell's record: the destination PERSONA (an x-only key, never a runtime key:
//! the runtime key is read from the host's current contact row at departure, D2) and an **ordinal**. The
//! table also holds `next_ordinal`, persisted (`WorldSave` field 68, [`SavedGates`]).
//!
//! **Ordinals** (D4): one is allocated when a destination is set on an arch with none, or changed to a
//! different persona; setting the same persona again keeps it; clearing removes the record, and setting
//! again allocates a new one. They only ever grow, so no two records share one. A line never outlives its
//! arch block: `World::set_block` retires the cell ([`Gates::retire`]) whenever the arch leaves the cell
//! or arrives at it (a break, a replacement, a blast, `/we`), and a load drops a record whose cell is not
//! an arch ([`restore`]). A replaced arch therefore starts with no line. A piston never moves an arch (it
//! is not on `piston::is_pushable`'s list).
//!
//! **The working arches** (D4, S12b): the world's one line, the record with the lowest ordinal whose layout
//! is valid, ordered by `(ordinal, y, z, x)` for safety ([`working_arch`]); then, for each Place whose
//! Station stands (Great Work id 2, `works::raise::live_gift`), up to its gift's `extra_arches` more arches
//! inside that Place, in the same order ([`working_arches`]). Every other arch is dark.
//!
//! **Which worlds hold lines** (the keep's role, `plan_keep::KeepRole`, as `plan_tables` does): `Keeps` (a
//! plain local world, `--solo-hosted`, a lending host, a dedicated server) reads, sets, retires and
//! honours them; `Asleep` (a two-world `--no-lend` host, a BRIDGE) carries the loaded field and saves it
//! back byte for byte, but sets, retires and honours nothing: the Gate is off there (lamp dark); `Off` (a
//! joined client's world) holds none.
//!
//! **Who sets a line** (D13): only the host's own seat, local seat 0 of the machine that owns the world
//! (a plain local world or a lending host), and only to one of the host's current Kin/Kith contacts
//! ([`set_line_as`], [`clear_line_as`]; the book glue is `gates_host`). A joiner, a second screen seat,
//! a dedicated server's operator and a joined client are refused; no packet sets a line.
//!
//! **What a viewer is told** (D5, `gates_wire`): per arch, a [`Lamp`] and a `has_line` bit, never the
//! persona, a runtime key or a pet name. The lamp is per viewer: `LitForYou` goes only to the viewer whose
//! verified persona the working arch names, while that persona is on the host's [`LineContacts`].
//!
//! **Names a person** (D14): kept in the owner's own save and autosave; dropped by a world export, an
//! import from outside, a fork (and its recoverable autosave), and a handover's transfer copy, and refused
//! at the handover checkpoint (`checkpoint::validate_neutral`). A joiner's sidecar never carries it.
//!
//! Nothing here reads a clock or the OS: the table steps on its own counter only (`tick_determinism_lint`).

// The web taster hosts nobody: the lamp, the working arch and the viewer's list are read only by the native
// authority's per-joiner send (`gates_wire`), so they are never called there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::block;
use crate::plan_keep::KeepRole;
use crate::world::World;

/// A world cell.
pub type Cell = (i32, i32, i32);

/// A persona's x-only public key, as a contact row holds it (`contacts::Contact::pubkey`).
pub type Persona = [u8; 32];

/// One arch's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub destination: Persona,
    pub ordinal: u64,
}

/// One line in a save.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLine {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub destination: Persona,
    pub ordinal: u64,
}

/// Field 68: every line, sorted by cell, and the next ordinal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedGates {
    pub lines: Vec<SavedLine>,
    pub next_ordinal: u64,
}

/// Why a line was not set or cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRefusal {
    /// The world does not keep lines (a `--no-lend` host's, or a joined client's).
    NoGateHere,
    /// The cell holds no Gate Arch.
    NotAnArch,
    /// D13 — the asker is not the host's own seat (local seat 0 of the machine that owns the world): a
    /// joiner, a second screen seat, or a dedicated server's operator (which has no local seat).
    NotTheHost,
    /// D13 — the destination is not one of the host's current Kin/Kith contacts.
    NotAContact,
}

/// D13 — the seat asking to set or clear a line, as the authority holding the world sees it: its slot
/// index, and how many of the authority's slots are local screen seats (a `HostedServer`'s
/// `num_local_players`, a local world's player count; a dedicated server has none). Slots below
/// `local_seats` are this machine's screen seats; every other slot is a joiner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub slot: usize,
    pub local_seats: usize,
}

impl Seat {
    /// The host's own seat: local seat 0 of the machine that owns the world.
    pub fn is_host(self) -> bool {
        self.slot == 0 && self.local_seats > 0
    }
}

/// D5, D6, D13 — the host's current Kin/Kith contacts that count (the book's play rule and household
/// approval, minus every block), as x-only persona keys and nothing else: no runtime key and no pet name
/// ever enters it. Built from the book on this machine (`gates_host::line_contacts`); empty is nobody.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineContacts(Vec<Persona>);

impl LineContacts {
    /// The list from persona keys (sorted and deduplicated).
    pub fn from_keys(mut keys: Vec<Persona>) -> LineContacts {
        keys.sort_unstable();
        keys.dedup();
        LineContacts(keys)
    }

    /// Whether `persona` is on the list.
    pub fn holds(&self, persona: &Persona) -> bool {
        self.0.binary_search(persona).is_ok()
    }

    /// Tier 3 S13 — the persona keys on the list (sorted).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn keys(&self) -> &[Persona] {
        &self.0
    }

    /// S11b G3a (S12a-04) — who is on both lists (the last push and the host's files read now).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn both(&self, other: &LineContacts) -> LineContacts {
        LineContacts(self.0.iter().filter(|p| other.holds(p)).copied().collect())
    }
}

/// D13 — the authority's setter: `seat` sets the line at `cell` to `destination`. Only the host's own seat
/// ([`Seat::is_host`]) may, only to a persona on the host's `contacts`, and only in a world that keeps, on a
/// Gate Arch. Every refusal leaves the table as it was. Both host paths (a plain local world and a lending
/// host) reach it through `gates_host::set_line_from_book`.
pub fn set_line_as(
    world: &mut World,
    seat: Seat,
    cell: Cell,
    destination: Persona,
    contacts: &LineContacts,
) -> Result<u64, LineRefusal> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Err(LineRefusal::NoGateHere);
    }
    if !seat.is_host() {
        return Err(LineRefusal::NotTheHost);
    }
    if !contacts.holds(&destination) {
        return Err(LineRefusal::NotAContact);
    }
    set_line(world, cell, destination)
}

/// D13 — the authority's clear: only the host's own seat, in a world that keeps.
pub fn clear_line_as(world: &mut World, seat: Seat, cell: Cell) -> Result<bool, LineRefusal> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Err(LineRefusal::NoGateHere);
    }
    if !seat.is_host() {
        return Err(LineRefusal::NotTheHost);
    }
    clear_line(world, cell)
}

/// D5 — an arch's lamp for one viewer. On the wire as a byte ([`Lamp::to_wire`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    /// Not the working arch (or the Gate is off in this world).
    Dark,
    /// The working arch, for anyone it does not name.
    Lit,
    /// The working arch, for the viewer whose verified persona it names while that persona is one of the
    /// host's current Kin/Kith contacts. Tells that viewer their own key and nothing else.
    LitForYou,
}

impl Lamp {
    pub const fn to_wire(self) -> u8 {
        match self {
            Lamp::Dark => 0,
            Lamp::Lit => 1,
            Lamp::LitForYou => 2,
        }
    }

    /// A byte from the wire; an unknown value reads as `Dark` (it opens nothing).
    pub const fn from_wire(b: u8) -> Lamp {
        match b {
            1 => Lamp::Lit,
            2 => Lamp::LitForYou,
            _ => Lamp::Dark,
        }
    }
}

/// D5 — the lamp of the line `line` for `viewer` (its verified persona; `None` a guest), given whether its
/// arch is one of the world's working arches (`working`, [`is_working`]) and the host's `contacts`.
pub fn lamp_for(working: bool, line: &Line, viewer: Option<&Persona>, contacts: &LineContacts) -> Lamp {
    if !working {
        Lamp::Dark
    } else if viewer.is_some_and(|v| *v == line.destination && contacts.holds(v)) {
        Lamp::LitForYou
    } else {
        Lamp::Lit
    }
}

/// The lines of a world, and (asleep) the field exactly as it was loaded.
#[derive(Clone, Debug, Default)]
pub struct Gates {
    lines: BTreeMap<Cell, Line>,
    next_ordinal: u64,
    carried: Option<Option<SavedGates>>,
}

impl Gates {
    /// Forget everything (a world reset or a restore).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The line at `cell`, if it has one.
    pub fn line_at(&self, cell: Cell) -> Option<Line> {
        self.lines.get(&cell).copied()
    }

    /// Every line, by cell.
    pub fn lines(&self) -> impl Iterator<Item = (Cell, Line)> + '_ {
        self.lines.iter().map(|(c, l)| (*c, *l))
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The ordinal the next new line takes.
    pub fn next_ordinal(&self) -> u64 {
        self.next_ordinal
    }

    /// The arch at `cell` has gone (or one has arrived where a stale record stood): its line goes. Called by
    /// `World::set_block` in a world that keeps, outside `edit`, as `plan_keep::retire_cell` is.
    pub(crate) fn retire(&mut self, cell: Cell) {
        self.lines.remove(&cell);
    }
}

/// D4, D13's core — set the line at `cell` to `destination`, returning its ordinal. The same persona again
/// keeps the ordinal; a different persona, or an arch with none, takes a fresh one. Only in a world that
/// keeps, and only on a Gate Arch. Who may set, and to whom, is [`set_line_as`]'s rule (D13): nothing else
/// calls this outside tests.
pub fn set_line(world: &mut World, cell: Cell, destination: Persona) -> Result<u64, LineRefusal> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Err(LineRefusal::NoGateHere);
    }
    if world.get_block(cell.0, cell.1, cell.2) != block::GATE_ARCH {
        return Err(LineRefusal::NotAnArch);
    }
    let gates = &mut world.gates;
    if let Some(line) = gates.lines.get(&cell)
        && line.destination == destination
    {
        return Ok(line.ordinal);
    }
    let ordinal = gates.next_ordinal;
    gates.next_ordinal = ordinal.saturating_add(1);
    gates.lines.insert(cell, Line { destination, ordinal });
    Ok(ordinal)
}

/// D4 — clear the line at `cell`. Returns whether there was one. Only in a world that keeps. Who may is
/// [`clear_line_as`]'s rule.
pub fn clear_line(world: &mut World, cell: Cell) -> Result<bool, LineRefusal> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Err(LineRefusal::NoGateHere);
    }
    Ok(world.gates.lines.remove(&cell).is_some())
}

/// D11 — how many straight level cells of track a run-up needs, and how many of them a cart must have
/// rolled over, moving in towards the arch, when it enters the buffer for the ride to count.
pub const RUN_UP_CELLS: u32 = 16;

/// D11 as one unit (R-J1a-1): the arch whose keystone is at `keystone`, laid out to carry a line. Made only by
/// [`layout_of`]; the trigger (`cart::tick_carts`) reads the same value, so the lamp and the ride cannot
/// disagree about where the run-up is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The keystone (the Gate Arch block), where the line is kept.
    pub keystone: Cell,
    /// The buffer cell of track under it, a terminus: where the cart parks.
    pub buffer: Cell,
    /// One step along the run-up, AWAY from the buffer (`(dx, dz)`, one of the four horizontal units).
    pub out: (i32, i32),
    /// How many run-up cells lead into the buffer: at least [`RUN_UP_CELLS`]; the last is beside the lamp.
    pub cells: i32,
}

impl Layout {
    /// Which run-up cell `c` is, counting from the buffer (`1` is the cell next to it, [`Layout::cells`] the
    /// one beside the lamp); `None` when it is not one.
    pub fn run_up_index(&self, c: Cell) -> Option<i32> {
        let (b, (dx, dz)) = (self.buffer, self.out);
        if c.1 != b.1 {
            return None;
        }
        let k = if dx != 0 { (c.0 - b.0) * dx } else { (c.2 - b.2) * dz };
        let on_line = if dx != 0 { c.2 == b.2 } else { c.0 == b.0 };
        (on_line && (1..=self.cells).contains(&k)).then_some(k)
    }

    /// D11 [R2-N2] — a cart's run-up count after it hops from `from` to `to`: one more when it leaves a
    /// run-up cell moving in towards the arch (so a cart that sets off from the cell beside the lamp has
    /// counted every run-up cell when it enters the buffer), else nothing (any other hop starts it again).
    pub fn count_after_hop(&self, count: u32, from: Cell, to: Cell) -> u32 {
        let inward = (from.0 - self.out.0, from.1, from.2 - self.out.1);
        if to == inward && self.run_up_index(from).is_some() { count.saturating_add(1) } else { 0 }
    }

    /// Whether the hop `from` to `to` enters the buffer, moving towards the arch.
    pub fn enters_buffer(&self, from: Cell, to: Cell) -> bool {
        to == self.buffer && self.run_up_index(from) == Some(1)
    }
}

/// Is the cell a full solid block (a cube, not a slab, stair or other shaped block)?
pub(crate) fn full_solid(world: &World, (x, y, z): Cell) -> bool {
    let id = world.get_block(x, y, z);
    crate::plan_wash::blocks().is_solid(id) && !crate::block_shape::is_shaped(id)
}

/// The track cells a cart at `c` could roll to (the flat four and their ramps), as `rail::next_track_step`
/// reads them.
pub(crate) fn track_links(world: &World, c: Cell) -> impl Iterator<Item = Cell> + '_ {
    crate::rail::linked_neighbours(c)
        .into_iter()
        .filter(move |n| world.get_block(n.0, n.1, n.2) == crate::rail::TRACK)
}

/// D11 as one unit, R-J1a-1's geometry: the keystone a Gate Arch; under it two clear cells and the buffer,
/// a TRACK terminus (its only link one flat cell of track, so a cart parks there); a post of full solid
/// blocks each side of the buffer across the track, from the buffer's level to the top row (the top row's
/// ends); and a run-up of at least [`RUN_UP_CELLS`] straight level track cells into the buffer from that one
/// side, each but the first linked only to the cells before and after it (no bend, slope or branch), the
/// first with a Signal Lamp beside it. `None`: the arch carries no line (its lamp is dark).
pub fn layout_of(world: &World, keystone: Cell) -> Option<Layout> {
    let at = |c: Cell| world.get_block(c.0, c.1, c.2);
    if at(keystone) != block::GATE_ARCH {
        return None;
    }
    let buffer = buffer_of(keystone);
    let (bx, by, bz) = buffer;
    if at(buffer) != crate::rail::TRACK {
        return None;
    }
    // R-J3a-2 — ANYTHING in the two interior cells (water, a torch, not only a solid block) takes the line
    // out of work (S11b, S12a-10).
    if (1..KEYSTONE_ABOVE_BUFFER).any(|dy| at((bx, by + dy, bz)) != block::AIR) {
        return None;
    }
    // The terminus: exactly one link, a flat one, which names the run-up's side.
    let mut links = track_links(world, buffer);
    let first = links.next()?;
    if links.next().is_some() || first.1 != by {
        return None;
    }
    let out = (first.0 - bx, first.2 - bz);
    let across = (out.1, out.0);
    for side in [1, -1] {
        let (px, pz) = (bx + across.0 * side, bz + across.1 * side);
        if (0..=KEYSTONE_ABOVE_BUFFER).any(|dy| !full_solid(world, (px, by + dy, pz))) {
            return None;
        }
    }
    let cell = |k: i32| (bx + out.0 * k, by, bz + out.1 * k);
    let lamp_beside = |c: Cell| {
        [1, -1].into_iter().any(|side| at((c.0 + across.0 * side, c.1, c.2 + across.1 * side)) == block::SIGNAL_LAMP)
    };
    // D11 sets a least length only (S11b, S12a-11): the run-up is followed, however long, until its lamp or
    // until it stops being straight track (the first cell that is not track ends it, and the world's track is
    // finite, so the walk ends).
    for k in 1.. {
        let here = cell(k);
        if at(here) != crate::rail::TRACK {
            return None;
        }
        if k >= RUN_UP_CELLS as i32 && lamp_beside(here) {
            return Some(Layout { keystone, buffer, out, cells: k });
        }
        // Not the first cell: the run-up goes on, straight, and the cart must roll through.
        let (before, after) = (cell(k - 1), cell(k + 1));
        if track_links(world, here).any(|n| n != before && n != after) {
            return None;
        }
    }
    None
}

/// S12c (spec B §5.4) — how many cells out from the buffer an arrival's cart starts on the run-up.
pub const ARRIVAL_RUN_UP_CELL: i32 = 2;

/// S12c — an arrival's cart for `layout`: its run-up cell [`ARRIVAL_RUN_UP_CELL`] out from the buffer and
/// the cell it is taken to have come from (the one nearer the buffer), so it rolls on away from the arch.
/// `None` when the run-up is too short to hold it (never, for a laid-out arch).
pub fn arrival_cart_cells(layout: &Layout) -> Option<(Cell, Cell)> {
    if layout.cells < ARRIVAL_RUN_UP_CELL + 1 {
        return None;
    }
    let (b, (dx, dz)) = (layout.buffer, layout.out);
    let at = |k: i32| (b.0 + dx * k, b.1, b.2 + dz * k);
    Some((at(ARRIVAL_RUN_UP_CELL), at(ARRIVAL_RUN_UP_CELL - 1)))
}

/// S12e — marks a cart the Gate put on a run-up for an arrival, so a later arrival may take it again instead
/// of stacking a fresh one. An ECS tag only: never saved and never sent, so no save or wire change; after the
/// world is saved and reopened the cart is an ordinary cart (still taken from the buffer, below).
pub struct ArrivalCart;

/// S12e — the cart an arrival at `layout` may take instead of a fresh one, if any: nobody rides it and it
/// carries nothing, and it is either one the Gate put out for an arrival (this session, [`ArrivalCart`]) on
/// the buffer or the run-up, or one on the buffer that rolled in from the run-up (it rode in through the arch
/// and stayed behind, §5.3 step 5; parked, or saved on its hop in). The arrival's own cell first, then the buffer, then out along the run-up. A cart someone
/// placed on the run-up, a ridden cart and a laden cart are never taken.
fn reusable_arrival_cart(ecs: &hecs::World, layout: &Layout, arrival: Cell) -> Option<hecs::Entity> {
    let (b, (dx, dz)) = (layout.buffer, layout.out);
    let run_up_k = |c: Cell| -> Option<i32> {
        let k = if dx != 0 { (c.0 - b.0) * dx } else { (c.2 - b.2) * dz };
        (c == (b.0 + dx * k, b.1, b.2 + dz * k) && (0..=layout.cells).contains(&k)).then_some(k)
    };
    let mut best: Option<(i32, hecs::Entity)> = None;
    for (e, (cart, marked, ridden)) in
        ecs.query::<(&crate::cart::CartData, Option<&ArrivalCart>, Option<&crate::entity::Ridden>)>().iter()
    {
        let Some(k) = run_up_k(cart.cell) else { continue };
        let empty = cart.cargo.slots.iter().all(Option::is_none);
        // Rolled in from the run-up (review fix: a cart placed on the buffer has no `came_from`; a cart saved
        // on its hop into the buffer still has its speed, so speed is not asked).
        let left_on_buffer = k == 0 && cart.came_from == Some((b.0 + dx, b.1, b.2 + dz));
        if ridden.is_some() || !empty || !(marked.is_some() || left_on_buffer) {
            continue;
        }
        // Rank: the arrival's own cell, then the buffer, then the rest outwards.
        let rank = if cart.cell == arrival { -1 } else { k };
        if best.is_none_or(|(r, _)| rank < r) {
            best = Some((rank, e));
        }
    }
    best.map(|(_, e)| e)
}

/// Rail polish (spec B §5.4) — where an arrival's cart brakes: the run-up cell furthest out, the lamp's own cell
/// first, that `ok` accepts (a body can stand there and no other cart stands there), counting in towards
/// [`ARRIVAL_RUN_UP_CELL`]; that cell itself when no cell further out will do. Never past the lamp, so an
/// arrival never rolls on into the rest of the world's track.
pub fn arrival_stop_cell(layout: &Layout, ok: impl Fn(Cell) -> bool) -> Cell {
    let (b, (dx, dz)) = (layout.buffer, layout.out);
    let at = |k: i32| (b.0 + dx * k, b.1, b.2 + dz * k);
    ((ARRIVAL_RUN_UP_CELL + 1)..=layout.cells).rev().map(at).find(|&c| ok(c)).unwrap_or(at(ARRIVAL_RUN_UP_CELL))
}

/// S12c (spec B §5.3, §5.4) — the one arrival cart, for both ends: a cart on the run-up of the arch at
/// `keystone` ([`arrival_cart_cells`]), rolling away from the arch at [`crate::cart::CART_SPEED`], in `ecs`
/// (the far authority's, or the rider's own world's). `None`, and nothing spawned or moved, when the arch is
/// not laid out, `can_stand` says a body could not stand on the cell, or a cart that may not be taken stands
/// on it (the caller then stands the rider on the buffer, else on ground near the arch). The caller seats its
/// rider in it.
///
/// Rail polish (spec B §5.4) — the cart brakes on the run-up cell [`arrival_stop_cell`] picks (the lamp's own
/// cell when a body can stand there), and its rider stays seated there until they hop off
/// ([`crate::cart::StopAt`], [`crate::cart::HoldsRider`]): an arrival comes out of the arch seated and ends
/// up seated where the ride back starts, never stood up at the far end with no idea how it got there.
///
/// S12e — an empty cart an earlier crossing left there ([`reusable_arrival_cart`]) is taken and sent out
/// again before a fresh one is made, so arrivals do not pile carts up at the run-up's end.
pub fn spawn_arrival_cart(
    world: &World,
    ecs: &mut hecs::World,
    keystone: Cell,
    can_stand: impl Fn(glam::Vec3) -> bool,
) -> Option<hecs::Entity> {
    let layout = layout_of(world, keystone)?;
    let (cell, came_from) = arrival_cart_cells(&layout)?;
    let body_at = |c: Cell| glam::Vec3::new(c.0 as f32 + 0.5, c.1 as f32, c.2 as f32 + 0.5);
    if !can_stand(body_at(cell)) {
        return None;
    }
    let reuse = reusable_arrival_cart(ecs, &layout, cell);
    let other_cart_on = |c: Cell| ecs.query::<&crate::cart::CartData>().iter().any(|(e, d)| d.cell == c && Some(e) != reuse);
    if other_cart_on(cell) {
        return None;
    }
    let stop = arrival_stop_cell(&layout, |c| !other_cart_on(c) && can_stand(body_at(c)));
    let sent = crate::cart::CartData { cell, came_from: Some(came_from), speed: crate::cart::CART_SPEED, ..Default::default() };
    let cart = match reuse {
        Some(e) => {
            if let Ok(mut data) = ecs.get::<&mut crate::cart::CartData>(e) {
                // Its hull and (empty) store stay its own; where it is and how it moves are the arrival's.
                *data = crate::cart::CartData { hull: data.hull, cargo: std::mem::take(&mut data.cargo), ..sent };
            }
            if let Ok(mut pos) = ecs.get::<&mut crate::entity::Position>(e) {
                pos.0 = crate::cart::cell_centre(cell);
            }
            e
        }
        None => crate::cart::spawn_cart_from(ecs, sent),
    };
    let _ = ecs.insert(cart, (ArrivalCart, crate::cart::StopAt(Some(stop)), crate::cart::HoldsRider));
    Some(cart)
}

/// Rail polish (spec B §5.4) — how far round the arch [`arrival_ground`] looks: run-up cells out from the
/// buffer, cells either side across the track, and cells down a column.
const GROUND_ALONG: i32 = 8;
const GROUND_ACROSS: i32 = 2;
const GROUND_DOWN: i32 = 24;

/// Rail polish (spec B §5.4) — where an arrival stands when neither the cart cell nor the buffer will hold a
/// body (no deck under the arch, say): the highest spot `can_stand` accepts from one cell over the track down
/// [`GROUND_DOWN`] cells, in the buffer's column, the run-up's and the columns either side, out to
/// [`GROUND_ALONG`] cells along the run-up (at each height, the buffer's column first, then along the run-up,
/// then the sides). On ground beside or under a floating run-up rather than in the air over it, so an arrival
/// is never dropped from a height. `None`: nothing near the arch (the caller keeps its own safe place, the join
/// spawn or the world's spawn point).
///
/// Each cell is tried at its foot heights: the cell's floor (a whole block's top under it) and, before it, the
/// top of every collision box `tops` reports inside the cell (world y; a bottom slab's at half a cell, a
/// stair's step), so a platform of partial blocks beside the run-up is found too.
pub fn arrival_ground(
    layout: &Layout,
    tops: impl Fn(i32, i32, i32) -> Vec<f32>,
    can_stand: impl Fn(glam::Vec3) -> bool,
) -> Option<glam::Vec3> {
    let (b, (dx, dz)) = (layout.buffer, layout.out);
    let across = (dz, dx);
    let along = GROUND_ALONG.min(layout.cells);
    let columns: Vec<(i32, i32)> = std::iter::once(0)
        .chain((1..=GROUND_ACROSS).flat_map(|s| [s, -s]))
        .flat_map(|side| (0..=along).map(move |k| (b.0 + dx * k + across.0 * side, b.2 + dz * k + across.1 * side)))
        .collect();
    ((b.1 - GROUND_DOWN)..=(b.1 + 1)).rev().find_map(|y| {
        let floor = y as f32;
        // The partial tops inside the cell, highest first, then the floor.
        let mut heights: Vec<(f32, (i32, i32))> = columns
            .iter()
            .flat_map(|&(x, z)| tops(x, y, z).into_iter().filter(move |&t| t > floor && t < floor + 1.0).map(move |t| (t, (x, z))))
            .collect();
        heights.sort_by(|a, b| b.0.total_cmp(&a.0));
        heights.extend(columns.iter().map(|&c| (floor, c)));
        heights
            .into_iter()
            .map(|(h, (x, z))| glam::Vec3::new(x as f32 + 0.5, h, z as f32 + 0.5))
            .find(|&at| can_stand(at))
    })
}

/// [`arrival_ground`] in `world`: the collision tops its blocks have, and a body standing exactly there
/// (`spawn_safety::can_stand_exactly`).
pub fn arrival_ground_in(world: &World, registry: &crate::block::BlockRegistry, layout: &Layout) -> Option<glam::Vec3> {
    arrival_ground(
        layout,
        |x, y, z| world.collision_boxes_at(x, y, z, registry).iter().map(|b| b.max[1]).collect(),
        |at| crate::spawn_safety::can_stand_exactly(world, registry, at),
    )
}

/// D11's layout check for the arch at `keystone` ([`layout_of`]).
pub fn layout_valid(world: &World, keystone: Cell) -> bool {
    layout_of(world, keystone).is_some()
}

/// D11, S12b — the working arches' layouts (empty when the world has none): what the cart trigger counts a
/// run-up against.
pub fn working_layouts(world: &World) -> Vec<Layout> {
    working_arches(world).into_iter().filter_map(|(cell, _)| layout_of(world, cell)).collect()
}

/// R-J3b2-3 — the Signal Lamp block(s) of the arch at `keystone`: beside the run-up's first cell, either side
/// across the track (`layout_of` accepts either). Empty when the layout is not valid (its lamp is dark).
pub fn lamp_cells(world: &World, keystone: Cell) -> Vec<Cell> {
    let Some(l) = layout_of(world, keystone) else { return Vec::new() };
    let (b, (dx, dz)) = (l.buffer, l.out);
    let first = (b.0 + dx * l.cells, b.1, b.2 + dz * l.cells);
    let across = (dz, dx);
    [1, -1]
        .into_iter()
        .map(|side| (first.0 + across.0 * side, first.1, first.2 + across.1 * side))
        .filter(|c| world.get_block(c.0, c.1, c.2) == block::SIGNAL_LAMP)
        .collect()
}

/// D4 — the world's one line: the working arch with the lowest ordinal (then y, z, x), the one a world holds
/// without a Station. `None` in a world that does not keep (a `--no-lend` host's: the Gate is off there), and
/// when no line qualifies. Tests read it; the game reads the whole set ([`working_arches`]).
#[cfg(test)]
pub fn working_arch(world: &World) -> Option<(Cell, Line)> {
    working_arches(world).into_iter().next()
}

/// D4, S12b — every working arch of the world, by `(ordinal, y, z, x)`: the lines whose cell holds a Gate Arch
/// and whose layout is valid, of which the first works anywhere (the world's one line) and each later one only
/// while the Place holding its column has a standing Station with room left in its gift ([`station_allowance`]).
/// Empty in a world that does not keep.
pub fn working_arches(world: &World) -> Vec<(Cell, Line)> {
    working_arches_by(world, layout_valid)
}

/// Is the arch at `cell` one of the world's working arches?
pub fn is_working(world: &World, cell: Cell) -> bool {
    working_arches(world).iter().any(|(c, _)| *c == cell)
}

/// [`working_arches`] with the layout check given (tests, and J3a's own check).
pub fn working_arches_by(world: &World, valid: impl Fn(&World, Cell) -> bool) -> Vec<(Cell, Line)> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Vec::new();
    }
    let mut lines: Vec<(Cell, Line)> = world
        .gates
        .lines()
        .filter(|(cell, _)| world.get_block(cell.0, cell.1, cell.2) == block::GATE_ARCH && valid(world, *cell))
        .collect();
    lines.sort_by_key(|((x, y, z), line)| (line.ordinal, *y, *z, *x));
    let mut out: Vec<(Cell, Line)> = Vec::new();
    let mut used: BTreeMap<crate::places::state::PlaceKey, u8> = BTreeMap::new();
    for (cell, line) in lines {
        if out.is_empty() {
            out.push((cell, line));
            continue;
        }
        let Some(place) = crate::places::works::place_key_at(world, cell.0, cell.2) else { continue };
        let n = used.entry(place).or_insert(0);
        if *n < station_allowance(world, place) {
            *n += 1;
            out.push((cell, line));
        }
    }
    out
}

/// S12b — how many arches past the world's one line the Place `place` may run: its standing Station's gift
/// (`extra_arches`, full or lesser, Spec W §3.7) while the Work stands and the Place is alive, else 0.
pub fn station_allowance(world: &World, place: crate::places::state::PlaceKey) -> u8 {
    use crate::works::def::{GiftKind, STATION};
    let Some(size) = crate::works::raise::live_gift(world, place, STATION) else { return 0 };
    crate::works::def::work(STATION)
        .and_then(|def| crate::works::raise::gift_of(def, size))
        .filter(|g| g.kind == GiftKind::Junction)
        .map_or(0, |g| g.extra_arches)
}

// ── A Gate join (D6, D7) ─────────────────────────────────────────────

/// D6 — what a refused Gate join is told, whatever the cause (a guest, a rider who is not one of the host's
/// current Kin/Kith contacts, no working arch naming the rider, the Gate off in this world): one sentence,
/// so the refusal discloses no relationship.
pub const NO_LINE: &str = "There's no line from them to you.";

/// How far the keystone (the Gate Arch block, R-J1a-1) stands above the arch's buffer cell of track.
pub const KEYSTONE_ABOVE_BUFFER: i32 = 3;

/// The buffer cell under the arch whose keystone is at `keystone`: where a cart parks and an arrival stands
/// (R-J1b-3).
pub const fn buffer_of(keystone: Cell) -> Cell {
    (keystone.0, keystone.1 - KEYSTONE_ABOVE_BUFFER, keystone.2)
}

/// D6 — the arch a Gate join by `rider` (its verified persona; `None` a guest) may arrive at: the first of the
/// world's working arches (S12b) whose lamp is `LitForYou` for the rider (the same predicate the lamp uses,
/// [`lamp_for`], R-J1b-1: the line names them and they are on the host's `contacts`). `None` refuses the
/// join with [`NO_LINE`].
pub fn line_for_rider(world: &World, rider: Option<&Persona>, contacts: &LineContacts) -> Option<Cell> {
    let rider = rider?;
    working_arches(world)
        .into_iter()
        .find(|(_, line)| lamp_for(true, line, Some(rider), contacts) == Lamp::LitForYou)
        .map(|(cell, _)| cell)
}

/// S12b — does the working arch at `keystone` name `rider` (its lamp `LitForYou` for them)? A ride into its
/// buffer is the rider's way home (packet 84), whichever of the world's working arches it is. (S12d: the
/// authority tells every ride into a working arch, so only the tests ask this now.)
#[cfg(test)]
pub fn names_rider_at(world: &World, keystone: Cell, rider: Option<&Persona>, contacts: &LineContacts) -> bool {
    let Some(rider) = rider else { return false };
    working_arches(world)
        .into_iter()
        .any(|(cell, line)| cell == keystone && lamp_for(true, &line, Some(rider), contacts) == Lamp::LitForYou)
}

// ── The trigger (D11) ────────────────────────────────────────────────

/// D11 — a joiner's ride through the working arch on the authority (`GameServer::gate_rides`): the slot
/// riding and the arch's keystone. `HostedServer` tells the rider (packet 84) of a ride into any working arch
/// (S12d; before it, only the arch naming the rider); nobody else ever hears of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GateRide {
    pub slot: usize,
    pub keystone: Cell,
}

/// D11 — the gate event a rider's own client holds after a ride into a working arch's buffer with a full
/// run-up, for the departure to act on at the frame boundary (J3b; never inside a tick: leaving tears the
/// hosted server down). `GameState::take_gate_trigger` drains it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateTrigger {
    /// The host's own seat (local seat 0) rode its own world's working arch: a plain local world (its client
    /// rolls the carts) or a lending host (its server does, `SimEvent::GateEntered`). The ride out (D9, D10).
    Own { keystone: Cell },
    /// The far host's server told this joined client that its cart entered a working arch (packet 84): the way
    /// home (D8) when the line names it, else riding on (S12d, `GameState::ride_on`). S12d fix round 1: `lamp`
    /// and `told` (the connection's salt and the line's tag) are the packet's own, judged at the ride
    /// (`gate_travel::far_ride`).
    Far { keystone: Cell, lamp: Lamp, told: Option<([u8; 32], [u8; 32])> },
}

// ── Save ─────────────────────────────────────────────────────────────

/// Field 68 of a save of `world`: a keeping world writes its lines (`None` when it has never had one); a
/// sleeping world writes back what it loaded; a joined client's world writes none.
pub fn capture(world: &World) -> Option<SavedGates> {
    let g = &world.gates;
    match (world.plan_keep.role(), &g.carried) {
        (KeepRole::Off, _) => None,
        (KeepRole::Asleep, Some(carried)) => carried.clone(),
        _ if g.lines.is_empty() && g.next_ordinal == 0 => None,
        _ => Some(SavedGates {
            lines: g
                .lines
                .iter()
                .map(|(&(x, y, z), l)| SavedLine { x, y, z, destination: l.destination, ordinal: l.ordinal })
                .collect(),
            next_ordinal: g.next_ordinal,
        }),
    }
}

/// Put a save's lines back on `world`, by its keep role (fixed when the world was entered). Run after the
/// chunks are in: a keeping world drops a record whose cell is not a Gate Arch (D4), and lifts
/// `next_ordinal` above every ordinal it kept, whatever a hand-made field says.
pub fn restore(world: &mut World, save: &crate::save::WorldSave) {
    world.gates.clear();
    match world.plan_keep.role() {
        KeepRole::Off => {}
        KeepRole::Asleep => world.gates.carried = Some(save.gates.clone()),
        KeepRole::Keeps => {
            let Some(saved) = &save.gates else { return };
            let mut lines = BTreeMap::new();
            let mut dropped = 0usize;
            for l in &saved.lines {
                if world.get_block(l.x, l.y, l.z) == block::GATE_ARCH {
                    lines.insert((l.x, l.y, l.z), Line { destination: l.destination, ordinal: l.ordinal });
                } else {
                    dropped += 1;
                }
            }
            if dropped > 0 {
                log::info!("gates: {dropped} line(s) whose arch is gone were dropped at load");
            }
            let above = lines.values().map(|l: &Line| l.ordinal.saturating_add(1)).max().unwrap_or(0);
            world.gates.next_ordinal = saved.next_ordinal.max(above);
            world.gates.lines = lines;
        }
    }
}

/// D14 — a copy another owner can hold (an export, an import from outside, a fork and its autosave, a
/// handover's transfer copy) carries no line: each names a person.
pub fn scrub(gates: &mut Option<SavedGates>) {
    *gates = None;
}
