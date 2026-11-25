//! Tier 3 S6a (decisions 2 and 6) — the keep in a save: `WorldSave` field 65, `plan_keep`.
//!
//! The saved types, what a save captures and what a restore puts back, and the migration of the plaques
//! that stood before this field. `places_save.rs` is the pattern.
//!
//! **`None` and `Some`.** `plan_keep: None` in a save means "this world's old plaques have not been migrated
//! yet". A world restored **awake** (role [`KeepRole::Keeps`]) always saves `Some`, empty or not. A world
//! opened **asleep** (a two-world `--no-lend` host) saves back exactly what it loaded, `None` included, byte
//! for byte, so its migration still waits. The meaning is carried by the value, never by the footer.
//!
//! **Restore** validates structure only and decodes no body: a binding whose body is missing is removed,
//! and a body no binding names is removed. A body is inflated (bounded, `plan_keep::inflate_bounded`) and
//! checked only when it is used (`plan_copy::body_for`).
//!
//! **Migration** (decision 6): when a save whose field is `None` is restored awake, each plaque row that
//! equals `ArchitectPlaqueData::from_plan(P)` of a shipped Plan `P` (chain, origin and no builder credit:
//! the whole row) is bound to `award_shipped(P)`, with `generated` false.
//!
//! **The export pass** (decision 2, at the export funnel `world_archive::pack_world_for_export`, which also
//! re-exports an archive's `WorldSave` without the world being opened): the author preflight reads each kept
//! blob under the Plan store's own 16 MiB bound and without the marker check ([`export_reading`]); then every
//! kept body is checked as at use and written again from its decoded form ([`rewrite_for_export`]), and one
//! that fails goes with its bindings. `None` stays `None`.

use crate::plan_keep::{KeepRole, PlanKeep, PlaquePlan};
use crate::save::WorldSave;
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// Field 65: every kept body by its marker, and every plaque cell's binding. Both sorted (bodies by marker,
/// plaques by cell). Names no player.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPlanKeep {
    pub bodies: Vec<SavedKeptPlan>,
    pub plaques: Vec<SavedPlaquePlan>,
}

/// One kept body: its marker and its deflated store encoding, one byte blob.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedKeptPlan {
    pub marker: [u8; 32],
    /// Read through serde's byte-buffer path, not as a sequence of elements (handover's bounded decoder
    /// charges every sequence element 128 bytes and more, `handover/checkpoint/bounded_decode.rs`). Encoded
    /// as bincode encodes any byte vector: a `u64` length and the bytes.
    #[serde(with = "blob")]
    pub body: Vec<u8>,
}

/// One plaque cell's binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPlaquePlan {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub marker: [u8; 32],
    /// A village installed it: restores the cell's `procgen_plaque_sources` flag.
    pub generated: bool,
}

/// A byte vector written and read as one blob (`serialize_bytes` / `deserialize_byte_buf`).
mod blob {
    use serde::de::{Deserializer, SeqAccess, Visitor};
    use serde::ser::Serializer;

    pub fn serialize<S: Serializer>(bytes: &impl AsRef<[u8]>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(bytes.as_ref())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        d.deserialize_byte_buf(Blob)
    }

    struct Blob;

    impl<'de> Visitor<'de> for Blob {
        type Value = Vec<u8>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a byte blob")
        }

        fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Vec<u8>, E> {
            Ok(v.to_vec())
        }

        fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Vec<u8>, E> {
            Ok(v)
        }

        /// A self-describing format (JSON) writes bytes as a list of numbers.
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
            let mut out = Vec::new();
            while let Some(b) = seq.next_element::<u8>()? {
                out.push(b);
            }
            Ok(out)
        }
    }
}

/// The saved form of a keep's maps, sorted.
pub fn saved_form(keep: &PlanKeep) -> SavedPlanKeep {
    SavedPlanKeep {
        bodies: keep.bodies().map(|(marker, body)| SavedKeptPlan { marker, body: body.to_vec() }).collect(),
        plaques: keep
            .bindings()
            .map(|((x, y, z), p)| SavedPlaquePlan { x, y, z, marker: p.marker, generated: p.generated })
            .collect(),
    }
}

/// Field 65 of a save of `world`. A keeping world always writes `Some`, empty or not (its old plaques have
/// been migrated). A sleeping world writes back exactly what it was restored with (`None` included); one
/// that went to sleep after it was opened awake writes its maps. A joined client's world keeps nothing and
/// writes `None`.
pub fn capture(world: &World) -> Option<SavedPlanKeep> {
    let keep = &world.plan_keep;
    match keep.role() {
        KeepRole::Keeps => Some(saved_form(keep)),
        KeepRole::Asleep => match keep.carried() {
            Some(loaded) => loaded.clone(),
            None => Some(saved_form(keep)),
        },
        KeepRole::Off => None,
    }
}

/// Put a save's keep back on `world`, after its chunks and its plaque rows are in. The world's role was
/// fixed when it was entered: a keeping world validates the structure (or runs the migration for `None`);
/// a sleeping world carries the field as it is; a joined client's world takes nothing.
pub fn restore(world: &mut World, save: &WorldSave) {
    world.plan_keep.clear();
    match world.plan_keep.role() {
        KeepRole::Off => {}
        KeepRole::Asleep => world.plan_keep.carry(save.plan_keep.clone()),
        KeepRole::Keeps => match &save.plan_keep {
            None => migrate(world),
            Some(saved) => load(world, saved),
        },
    }
}

/// Structure only, no body decoded: every body is stored as it is (a repeated marker keeps the later
/// blob); a repeated cell keeps its later row, resolved before any body counts as named, so the earlier
/// row's body is named only if another winning row names it, and the generated flag is the winning row's
/// (review of S6a, finding 7); a binding whose body is missing is removed; a body no binding names is
/// removed; each generated binding sets its cell's `procgen_plaque_sources` flag.
fn load(world: &mut World, saved: &SavedPlanKeep) {
    for b in &saved.bodies {
        world.plan_keep.store_raw(b.marker, b.body.clone().into_boxed_slice());
    }
    let rows: std::collections::BTreeMap<(i32, i32, i32), PlaquePlan> = saved
        .plaques
        .iter()
        .map(|p| ((p.x, p.y, p.z), PlaquePlan { marker: p.marker, generated: p.generated }))
        .collect();
    let mut missing = 0usize;
    let mut named = BTreeSet::new();
    for (cell, p) in rows {
        if world.plan_keep.stored(&p.marker).is_none() {
            missing += 1;
            continue;
        }
        named.insert(p.marker);
        world.plan_keep.bind_raw(cell, p);
        if p.generated {
            world.procgen_plaque_sources.insert(cell);
        }
    }
    let unnamed: Vec<[u8; 32]> = world.plan_keep.bodies().map(|(m, _)| m).filter(|m| !named.contains(m)).collect();
    for m in &unnamed {
        world.plan_keep.drop_body(m);
    }
    if missing > 0 || !unnamed.is_empty() {
        log::warn!("plan keep: dropped {missing} binding(s) with no body and {} body(ies) nothing binds", unnamed.len());
    }
}

/// Each shipped Plan's plaque row, encoded, to the Plan: `ArchitectPlaqueData::from_plan(P)` (chain, origin,
/// no builder credit). Only a row that names one shipped Plan identifies it: a row with an empty chain would
/// be the row of every legacy Plan with no lineage and that origin, and a row two shipped Plans with
/// different awards would share names neither (no shipped Plan has either today; the guard keeps it so). Such rows are left out, so the
/// migration binds nothing there (the conservative reading of decision 6, reported with S6a step F2a).
pub(crate) fn shipped_rows() -> &'static HashMap<Vec<u8>, crate::plan::PlanData> {
    static ROWS: std::sync::LazyLock<HashMap<Vec<u8>, crate::plan::PlanData>> = std::sync::LazyLock::new(|| {
        let mut rows: HashMap<Vec<u8>, Option<crate::plan::PlanData>> = HashMap::new();
        for p in crate::plan_wash::shipped_plans().into_iter().filter(|p| !p.derivation_chain.is_empty()) {
            let row = bincode::serialize(&crate::plan::ArchitectPlaqueData::from_plan(&p)).expect("plaque row encodes");
            let award = crate::plan_wash::award_shipped(&p);
            rows.entry(row)
                .and_modify(|seen| {
                    if seen.as_ref().is_some_and(|q| crate::plan_wash::award_shipped(q) != award) {
                        *seen = None;
                    }
                })
                .or_insert(Some(p));
        }
        rows.into_iter().filter_map(|(row, p)| p.map(|p| (row, p))).collect()
    });
    &ROWS
}

/// Decision 6 — the migration of a save from before field 65: each plaque row equal, whole, to a shipped
/// Plan's is bound to that Plan's awarded form with `generated` false (an old row cannot say whether a
/// village or a player installed it). Every other row stays unbound.
fn migrate(world: &mut World) {
    let rows = shipped_rows();
    let mut found: Vec<((i32, i32, i32), crate::plan::PlanData)> = world
        .architect_plaques
        .iter()
        .filter_map(|(&cell, row)| {
            let bytes = bincode::serialize(row).ok()?;
            rows.get(&bytes).map(|p| (cell, crate::plan_wash::award_shipped(p)))
        })
        .collect();
    found.sort_unstable_by_key(|(cell, _)| *cell);
    for (cell, award) in &found {
        crate::plan_keep::bind(world, *cell, award, false);
    }
    if !found.is_empty() {
        log::info!("plan keep: bound {} plaque(s) from before the keep to their shipped Plans", found.len());
    }
}

// ── The export pass (decision 2) ────────────────────────────────────

/// The export preflight's reading of one kept blob: inflated under the Plan store's own bound
/// (`MAX_PRIVATE_BODY_BYTES`, 16 MiB), not the 1 MiB keepable bound, and decoded with the store's options
/// (fixint, the same limit, no bytes left over) but **without** the marker check. So a body whose bytes were
/// changed after it was kept (an author written into it changes its hash, and can take it past 1 MiB) is
/// still read. `None`: the blob does not inflate within the bound or does not decode; it is not a Plan and
/// names no one ([`rewrite_for_export`] removes it).
pub(crate) fn export_reading(blob: &[u8]) -> Option<crate::plan::PlanData> {
    use bincode::Options;
    let max = crate::action_capacity::MAX_PRIVATE_BODY_BYTES as u64;
    let payload = crate::plan_keep::inflate_bounded(blob, max)?;
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(max)
        .reject_trailing_bytes()
        .deserialize(&payload)
        .ok()
}

/// The preflight over field 65: whether any kept body, read by [`export_reading`], is a Plan `names` says
/// names an author. Read-only.
pub(crate) fn keep_names_an_author(
    keep: &Option<SavedPlanKeep>,
    names: impl Fn(&crate::plan::PlanData) -> bool,
) -> bool {
    keep.as_ref()
        .is_some_and(|k| k.bodies.iter().any(|b| export_reading(&b.body).is_some_and(|p| names(&p))))
}

/// The rewrite of field 65 for a world that leaves the machine (the export funnel, and the handover packer,
/// `handover::checkpoint::pack`), after any preflight: every kept body is checked as at use
/// (`plan_copy::checked`: inflates within 1 MiB with nothing after its stream, decodes with nothing left
/// over, hashes to its marker, is keepable) and written again from its decoded form, the engine's own
/// encoding; one that fails is removed with every binding that names its marker. So no byte of a blob the
/// checks did not read is repacked. A repeated marker is read as restore reads it ([`load`]): the later blob
/// is the one checked, and the earlier goes without unbinding the marker (review of S6a, finding 3). The
/// bodies keep their order. `None` stays `None`.
pub(crate) fn rewrite_for_export(keep: &mut Option<SavedPlanKeep>) {
    let Some(k) = keep else { return };
    let last: HashMap<[u8; 32], usize> = k.bodies.iter().enumerate().map(|(i, b)| (b.marker, i)).collect();
    let mut failed = BTreeSet::new();
    let bodies = std::mem::take(&mut k.bodies);
    for (i, mut b) in bodies.into_iter().enumerate() {
        if last[&b.marker] != i {
            continue;
        }
        match crate::plan_copy::checked(&b.body, b.marker) {
            Some(body) => {
                b.body = crate::plan_keep::deflate(&crate::plan_keep::encode(&body)).into_vec();
                k.bodies.push(b);
            }
            None => {
                failed.insert(b.marker);
            }
        }
    }
    k.plaques.retain(|p| !failed.contains(&p.marker));
}

/// Whether field 65 is as [`rewrite_for_export`] leaves it, in substance: no repeated marker, and every body
/// passes the copy check (`plan_copy::checked`). The handover packer's guard (`handover::checkpoint::pack`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the handover packer is native only"))]
pub(crate) fn is_washed(keep: &Option<SavedPlanKeep>) -> bool {
    let Some(k) = keep else { return true };
    let mut seen = BTreeSet::new();
    k.bodies.iter().all(|b| seen.insert(b.marker) && crate::plan_copy::checked(&b.body, b.marker).is_some())
}
