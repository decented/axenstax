//! The shelves in a save: `WorldSave` field 71, `library_shelves`.
//!
//! One byte blob, the bincode of every shelf in order, as the two Plan tables are and for the same reason (the
//! handover's decoder charges a nested row by its parts). `None` when no shelf holds anything. The bodies are in
//! field 65, so this field is read only beside it: [`wash_at_rest`] runs wherever the keep's does, after it, and
//! drops a drawing whose body is gone, fails its check or is not the design the row says.
//!
//! | Boundary | Function | The maker's key and mark | The drawing |
//! |---|---|---|---|
//! | Own save, autosave, open | [`capture`], [`restore`] | kept | kept |
//! | Handover | [`wash_at_rest`] at both ends | kept: the maker can still take it down | kept |
//! | Export, import, fork | [`scrub`] | dropped, so only the world's owner can take it down | kept |

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Drawing, ShelfAt, Shelves, FULL_DRAWINGS};
use crate::plan_keep::KeepRole;
use crate::plan_keep_save::SavedPlanKeep;
use crate::plan_tables::{DesignHash, SavedTable, MAX_ANCESTORS};
use crate::world::World;

/// The field's encoded size, at most. A full shelf is under 80 KiB, so this is more than a dozen full Libraries.
pub const MAX_SHELVES_BYTES: u64 = 1024 * 1024;

/// One shelf as a save holds it, its drawings by design hash.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct SavedShelf {
    at: ShelfAt,
    drawings: Vec<Drawing>,
}

type Rows = BTreeMap<ShelfAt, BTreeMap<DesignHash, Drawing>>;

fn saved(rows: &Rows) -> Vec<SavedShelf> {
    rows.iter()
        .filter(|(_, shelf)| !shelf.is_empty())
        .map(|(&at, shelf)| SavedShelf { at, drawings: shelf.values().cloned().collect() })
        .collect()
}

fn encode(rows: &Rows) -> Option<SavedTable> {
    let shelves = saved(rows);
    (!shelves.is_empty()).then(|| SavedTable { rows: bincode::serialize(&shelves).expect("the shelves encode") })
}

fn decode(field: &SavedTable) -> Option<Vec<SavedShelf>> {
    if field.rows.len() as u64 > MAX_SHELVES_BYTES {
        return None;
    }
    crate::bounded::decode(&field.rows, MAX_SHELVES_BYTES, crate::bounded::Trailing::Reject).ok()
}

/// Would the field with `drawing` added at `at` stay within [`MAX_SHELVES_BYTES`]?
pub(super) fn fits(shelves: &Shelves, at: ShelfAt, drawing: &Drawing) -> bool {
    let len = |v: bincode::Result<u64>| v.unwrap_or(u64::MAX);
    // A drawing on a shelf of its own is the most one adds, so the shelf's header is counted whether or not it is new.
    let added = len(bincode::serialized_size(&SavedShelf { at, drawings: vec![drawing.clone()] }));
    len(bincode::serialized_size(&saved(&shelves.rows))).saturating_add(added) <= MAX_SHELVES_BYTES
}

#[cfg(test)]
thread_local! {
    /// How many bodies [`sound`] has inflated and hashed on this thread.
    pub(crate) static BODY_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The field's rows that stand up beside `keep`, a field 65 its own wash has already been over: one row a design,
/// each naming a body that is there, passes the copy check and is that design. At most [`FULL_DRAWINGS`] a shelf and
/// [`MAX_ANCESTORS`] parents a drawing.
fn sound(shelves: Vec<SavedShelf>, keep: &Option<SavedPlanKeep>) -> Rows {
    let bodies: BTreeMap<[u8; 32], &[u8]> =
        keep.iter().flat_map(|k| &k.bodies).map(|b| (b.marker, b.body.as_slice())).collect();
    // What each body turns out to be, found once: a file can name one large body from thousands of shelves.
    let mut designs: BTreeMap<[u8; 32], Option<DesignHash>> = BTreeMap::new();
    let mut is_design = |d: &Drawing| {
        let found = designs.entry(d.body).or_insert_with(|| {
            let blob = bodies.get(&d.body)?;
            #[cfg(test)]
            BODY_CHECKS.set(BODY_CHECKS.get() + 1);
            crate::plan_copy::checked(blob, d.body).map(|body| crate::plan_wash::design_hash(&body))
        });
        *found == Some(d.design)
    };
    let mut rows = Rows::new();
    for s in shelves {
        let shelf = rows.entry(s.at).or_default();
        for mut d in s.drawings {
            if shelf.len() >= FULL_DRAWINGS || shelf.contains_key(&d.design) || !is_design(&d) {
                continue;
            }
            let extra = d.parents.len().saturating_sub(MAX_ANCESTORS);
            d.parents.drain(..extra);
            shelf.insert(d.design, d);
        }
    }
    rows.retain(|_, shelf| !shelf.is_empty());
    rows
}

/// Field 71 checked against a washed field 65. Whether it changed; a field that passes is left byte for byte. One
/// past its cap, or that cannot be read, goes whole.
pub(crate) fn wash_at_rest(field: &mut Option<SavedTable>, keep: &Option<SavedPlanKeep>) -> bool {
    let Some(was) = field.as_ref() else { return false };
    let washed = match decode(was) {
        Some(shelves) => encode(&sound(shelves, keep)),
        None => None,
    };
    if washed.as_ref() == Some(was) {
        return false;
    }
    log::warn!("library: a shelf row that could not be kept was dropped");
    *field = washed;
    true
}

/// Is the field as [`wash_at_rest`] leaves it? The handover packer's guard.
#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the handover is native only"))]
pub(crate) fn is_washed(field: &Option<SavedTable>, keep: &Option<SavedPlanKeep>) -> bool {
    !wash_at_rest(&mut field.clone(), keep)
}

/// Rule 9 — a copy that leaves its owner (an export, a fork) or arrives from a file: the drawings stay, and every
/// mark and key that names a maker goes. `keep` as [`wash_at_rest`] takes it.
pub(crate) fn scrub(field: &mut Option<SavedTable>, keep: &Option<SavedPlanKeep>) {
    let Some(shelves) = field.as_ref().map(decode) else { return };
    let mut rows = sound(shelves.unwrap_or_default(), keep);
    for d in rows.values_mut().flat_map(BTreeMap::values_mut) {
        d.mark = None;
        d.maker = None;
    }
    *field = encode(&rows);
}

/// Field 71 of a save of `world`, by the keep's role as field 65 is. A drawing held back for its save is written:
/// this is that save.
pub fn capture(world: &World) -> Option<SavedTable> {
    let shelves = world.plan_keep.shelves();
    match (world.plan_keep.role(), &shelves.carried) {
        (KeepRole::Off, _) => None,
        (KeepRole::Asleep, Some(loaded)) => loaded.clone(),
        _ => encode(&shelves.rows),
    }
}

/// Put the shelves back, from `plan_keep_save::restore` with the washed field 65 it is about to load. In before the
/// bodies are pruned, because a body only a shelf names is named.
pub(crate) fn restore(world: &mut World, field: &Option<SavedTable>, keep: &Option<SavedPlanKeep>) {
    let role = world.plan_keep.role();
    let mut field = field.clone();
    if role != KeepRole::Off {
        wash_at_rest(&mut field, keep);
    }
    let shelves = world.plan_keep.shelves_mut();
    *shelves = Shelves::default();
    match role {
        KeepRole::Off => {}
        KeepRole::Asleep => shelves.carried = Some(field),
        KeepRole::Keeps => {
            for s in field.as_ref().and_then(decode).unwrap_or_default() {
                shelves.rows.insert(s.at, s.drawings.into_iter().map(|d| (d.design, d)).collect());
            }
        }
    }
}
