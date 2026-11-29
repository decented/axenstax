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
//! or arrives at it (a break, a replacement, a blast, a piston, `/we`), and a load drops a record whose
//! cell is not an arch ([`restore`]). A replaced arch therefore starts with no line.
//!
//! **The working arch** (D4): one per world, the record with the lowest ordinal whose layout is valid,
//! ordered by `(ordinal, y, z, x)` for safety ([`working_arch`]). Every other arch is dark. A Station (a
//! later slice) is what lets a place hold more.
//!
//! **Which worlds hold lines** (the keep's role, `plan_keep::KeepRole`, as `plan_tables` does): `Keeps` (a
//! plain local world, `--solo-hosted`, a lending host, a dedicated server) reads, sets, retires and
//! honours them; `Asleep` (a two-world `--no-lend` host, a BRIDGE) carries the loaded field and saves it
//! back byte for byte, but sets, retires and honours nothing: the Gate is off there (lamp dark); `Off` (a
//! joined client's world) holds none.
//!
//! **Names a person** (D14): kept in the owner's own save and autosave; dropped by a world export, an
//! import from outside, a fork (and its recoverable autosave), and a handover's transfer copy, and refused
//! at the handover checkpoint (`checkpoint::validate_neutral`). A joiner's sidecar never carries it.
//!
//! Nothing here reads a clock or the OS: the table steps on its own counter only (`tick_determinism_lint`).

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
// BRIDGE: no production caller until J1b (the setter's authority and the lamp) and J2 (D6); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRefusal {
    /// The world does not keep lines (a `--no-lend` host's, or a joined client's).
    NoGateHere,
    /// The cell holds no Gate Arch.
    NotAnArch,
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
/// keeps, and only on a Gate Arch. Who may set, and to whom, is the caller's rule (J1b's authority).
// BRIDGE: no production caller until J1b (the setter's authority and the lamp) and J2 (D6); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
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

/// D4 — clear the line at `cell`. Returns whether there was one. Only in a world that keeps.
// BRIDGE: no production caller until J1b (the setter's authority and the lamp) and J2 (D6); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
pub fn clear_line(world: &mut World, cell: Cell) -> Result<bool, LineRefusal> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return Err(LineRefusal::NoGateHere);
    }
    Ok(world.gates.lines.remove(&cell).is_some())
}

/// D11's layout check for the arch at `cell`.
// BRIDGE: always true — replace with D11's layout (arch frame over a TRACK terminus buffer, a run-up of at
// least 16 straight level TRACK cells, the lamp beside its first cell) when J3a builds the trigger.
#[cfg_attr(not(test), allow(dead_code))]
pub fn layout_valid(_world: &World, _cell: Cell) -> bool {
    true
}

/// D4 — the world's one working arch: the line with the lowest ordinal (then y, z, x) whose cell holds a
/// Gate Arch and whose layout is valid. `None` in a world that does not keep (a `--no-lend` host's: the Gate
/// is off there), and when no line qualifies.
// BRIDGE: no production caller until J1b (the setter's authority and the lamp) and J2 (D6); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
pub fn working_arch(world: &World) -> Option<(Cell, Line)> {
    working_arch_by(world, layout_valid)
}

/// [`working_arch`] with the layout check given (tests, and J3a's own check).
// BRIDGE: no production caller until J1b (the setter's authority and the lamp) and J2 (D6); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
pub fn working_arch_by(world: &World, valid: impl Fn(&World, Cell) -> bool) -> Option<(Cell, Line)> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return None;
    }
    world
        .gates
        .lines()
        .filter(|(cell, _)| world.get_block(cell.0, cell.1, cell.2) == block::GATE_ARCH && valid(world, *cell))
        .min_by_key(|((x, y, z), line)| (line.ordinal, *y, *z, *x))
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
