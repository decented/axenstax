//! Tier 3 S6a (decisions 2 and 6) — the keep in a save: `WorldSave` field 65, `plan_keep`.
//!
//! The saved types, what a save captures and what a restore puts back, and the migration of the plaques
//! that stood before this field. `places_save.rs` is the pattern.
//!
//! **`None` and `Some`.** `plan_keep: None` in a save means "this world's old plaques have not been migrated
//! yet". A world restored **awake** (role [`KeepRole::Keeps`]) always saves `Some`, empty or not. A world
//! opened **asleep** (a two-world `--no-lend` host) is washed at rest too: when the wash drops nothing it
//! saves back exactly what it loaded, `None` included, byte for byte, so its migration still waits; when the
//! wash dropped something it saves the washed field. The meaning is carried by the value, never by the footer.
//!
//! **Washed when read** (review 2 of S6a; session decision D9, review 3): the engine never offers, copies, exports
//! or hands over a kept body it has not checked, and never writes an identity into field 65 itself (every insert
//! goes through `plan_keep::bind`'s keepable check, `install_built`'s wash, or [`restore`] after the wash). Bytes
//! already at rest in a `world.dat` file stay until the engine's next successful save of that world (a file-moving
//! limit: the console moves files byte for byte). [`wash_at_rest`] reads each body as a copy reads it (bounded
//! inflate and decode, `plan_copy::checked`) and drops one that fails with every binding that names it, after
//! resolving a repeated marker (the later blob) and a repeated plaque cell (the later row) as restore does. It
//! runs at every world open (here, for every role that holds anything), at every archive import
//! (`world_archive::unpack_world_for_import`), in the handover receiver before it writes a byte
//! (`handover::checkpoint::import`) and in the personal-record write at open
//! (`handover::live::personal_adapter::write_world_snapshot`). It only drops: a body that passes is kept byte for byte.
//!
//! **Restore** then validates structure: a binding whose body is missing is removed, and a body no binding
//! names is removed. A body is inflated again (bounded, `plan_keep::inflate_bounded`) and checked when it is
//! used (`plan_copy::body_for`).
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
pub(crate) mod blob {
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
/// been migrated). A sleeping world writes back what it carries (`None` included): exactly what it was
/// restored with when the open's wash dropped nothing, the washed field otherwise ([`restore`]); one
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
///
/// Every role that holds anything washes the field at rest first ([`wash_at_rest`]). A sleeping world
/// carries the field byte for byte only when the wash dropped nothing, and the washed field otherwise.
pub fn restore(world: &mut World, save: &WorldSave) {
    world.plan_keep.clear();
    match world.plan_keep.role() {
        KeepRole::Off => {}
        KeepRole::Asleep => {
            let mut washed = save.plan_keep.clone();
            let carried = if wash_at_rest(&mut washed) { washed } else { save.plan_keep.clone() };
            crate::works::library_shelf::save::restore(world, &save.library_shelves, &carried);
            world.plan_keep.carry(carried);
        }
        KeepRole::Keeps => {
            let mut washed = save.plan_keep.clone();
            wash_at_rest(&mut washed);
            crate::works::library_shelf::save::restore(world, &save.library_shelves, &washed);
            match &washed {
                None => migrate(world),
                Some(saved) => load(world, saved),
            }
        }
    }
}

/// A repeated plaque cell resolved as restore resolves it: the later row wins. Sorted by cell. The one rule
/// for [`load`] and the wash (so an export can never hand a cell back to an earlier row; review 2 of S6a).
pub(crate) fn resolve_cells(plaques: &[SavedPlaquePlan]) -> Vec<SavedPlaquePlan> {
    let rows: std::collections::BTreeMap<(i32, i32, i32), SavedPlaquePlan> =
        plaques.iter().map(|p| ((p.x, p.y, p.z), *p)).collect();
    rows.into_values().collect()
}

/// Structure, on a field [`restore`] has already washed ([`wash_at_rest`]): every body is stored as it is (a
/// repeated marker keeps the later blob); a repeated cell keeps its later row ([`resolve_cells`]), resolved
/// before any body counts as named, so the earlier
/// row's body is named only if another winning row or a Library's shelf names it, and the generated flag is the winning row's
/// (review of S6a, finding 7); a binding whose body is missing is removed; a body no binding or shelf names is
/// removed; each generated binding sets its cell's `procgen_plaque_sources` flag.
fn load(world: &mut World, saved: &SavedPlanKeep) {
    for b in &saved.bodies {
        world.plan_keep.store_raw(b.marker, b.body.clone().into_boxed_slice());
    }
    let mut missing = 0usize;
    let mut named = BTreeSet::new();
    for row in resolve_cells(&saved.plaques) {
        let (cell, p) = ((row.x, row.y, row.z), PlaquePlan { marker: row.marker, generated: row.generated });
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
    // One set for them all: a file can hold thousands of shelves and thousands of bodies.
    named.append(&mut world.plan_keep.shelves().bodies_named());
    let unnamed: Vec<[u8; 32]> = world.plan_keep.bodies().map(|(m, _)| m).filter(|m| !named.contains(m)).collect();
    for m in &unnamed {
        world.plan_keep.drop_body(m);
    }
    if missing > 0 || !unnamed.is_empty() {
        log::warn!("plan keep: dropped {missing} binding(s) with no body and {} body(ies) nothing names", unnamed.len());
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
    let max = crate::action_capacity::MAX_PRIVATE_BODY_BYTES as u64;
    let payload = crate::plan_keep::inflate_bounded(blob, max)?;
    // S11b G3b (H3) — the limit really kept (`bounded::decode`).
    crate::bounded::decode(&payload, max, crate::bounded::Trailing::Reject).ok()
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

/// The one wash of field 65 (review 2 of S6a). A repeated marker keeps its later blob (as [`load`] stores
/// it) and the earlier goes without unbinding the marker; a repeated plaque cell keeps its later row
/// ([`resolve_cells`]); then each remaining body is checked as at use (`plan_copy::checked`: inflates within
/// 1 MiB with nothing after its stream, decodes with nothing left over, hashes to its marker, is keepable),
/// and one that fails is removed with every binding that names its marker. So a cell whose winning row names
/// a failing body is left unbound, never handed back to an earlier row. `passed` sees each body that passes,
/// with its decoded form. The bodies keep their order; the rows come back sorted by cell. Whether anything
/// was removed (a blob, a row or a body).
fn wash(k: &mut SavedPlanKeep, mut passed: impl FnMut(&mut SavedKeptPlan, crate::plan::PlanData)) -> bool {
    let before = (k.bodies.len(), k.plaques.len());
    let last: HashMap<[u8; 32], usize> = k.bodies.iter().enumerate().map(|(i, b)| (b.marker, i)).collect();
    let mut failed = BTreeSet::new();
    let bodies = std::mem::take(&mut k.bodies);
    for (i, mut b) in bodies.into_iter().enumerate() {
        if last[&b.marker] != i {
            continue;
        }
        match crate::plan_copy::checked(&b.body, b.marker) {
            Some(body) => {
                passed(&mut b, body);
                k.bodies.push(b);
            }
            None => {
                failed.insert(b.marker);
            }
        }
    }
    k.plaques = resolve_cells(&k.plaques);
    k.plaques.retain(|p| !failed.contains(&p.marker));
    (k.bodies.len(), k.plaques.len()) != before
}

/// Field 65 washed at rest: [`wash`], keeping every body that passes byte for byte. Run at every world open
/// ([`restore`]), every archive import (`world_archive::unpack_world_for_import`) and by the handover
/// receiver before it writes (`handover::checkpoint::import`). Whether anything was removed. `None` stays
/// `None`.
pub(crate) fn wash_at_rest(keep: &mut Option<SavedPlanKeep>) -> bool {
    let Some(k) = keep else { return false };
    let dropped = wash(k, |_, _| {});
    if dropped {
        log::warn!("plan keep: a kept body, a repeated marker or a repeated plaque row was dropped by the wash");
    }
    dropped
}

/// The rewrite of field 65 for a world that leaves the machine (the export funnel, and the handover packer,
/// `handover::checkpoint::pack`), after any preflight: [`wash`], and every body that passes is written again
/// from its decoded form, the engine's own encoding, so no byte of a blob the checks did not read is
/// repacked. `None` stays `None`.
pub(crate) fn rewrite_for_export(keep: &mut Option<SavedPlanKeep>) {
    let Some(k) = keep else { return };
    wash(k, |b, body| b.body = crate::plan_keep::deflate(&crate::plan_keep::encode(&body)).into_vec());
}

/// Whether field 65 is as [`wash`] leaves it: no repeated marker, no repeated plaque cell, and every body
/// passes the copy check (`plan_copy::checked`). The handover packer's guard (`handover::checkpoint::pack`)
/// and the receipt's (`handover::checkpoint::receipt`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the handover is native only"))]
pub(crate) fn is_washed(keep: &Option<SavedPlanKeep>) -> bool {
    let mut copy = keep.clone();
    let Some(k) = &mut copy else { return true };
    !wash(k, |_, _| {})
}

/// Fixtures shared by the wash's tests (the world open, the archive import and the handover receiver).
#[cfg(test)]
pub(crate) mod fixtures {
    use crate::plan::PlanData;
    use std::io::Write;

    /// Does `needle` occur in `hay`?
    pub(crate) fn has(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    /// `bytes` as a deflate stream at `level`.
    pub(crate) fn deflate_at(bytes: &[u8], level: flate2::Compression) -> Vec<u8> {
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), level);
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    /// A body whose one trace of a person is `npub` in its derivation link: its title is the canonical two
    /// words of its design (so a check of the title alone passes it), and it is stored uncompressed under its
    /// own true marker, so the npub's bytes sit in the blob. `(body, marker, blob)`.
    pub(crate) fn author_in_a_link(npub: &str) -> (PlanData, [u8; 32], Vec<u8>) {
        let mut body = crate::plan_wash::washed(&crate::satoshi::starter_hut_plan());
        body.derivation_chain[0].author_npub = npub.into();
        assert_eq!(body.name, crate::plan_wash::washed(&body).name, "the title is canonical");
        assert!(body.author_npub.is_empty(), "no author on the body itself");
        assert!(!crate::plan_wash::is_award(&body), "but the link names a person");
        let m = crate::plan::marker(&body);
        let blob = deflate_at(&crate::plan_keep::encode(&body), flate2::Compression::none());
        assert!(has(&blob, npub.as_bytes()), "the npub's bytes are in the blob");
        (body, m, blob)
    }

    /// A valid award stored uncompressed: it passes the copy check, and a re-encode would change its bytes
    /// (so only a wash that keeps a passing body byte for byte leaves it as it is). `(award, marker, blob)`.
    pub(crate) fn loose_award(plan: &PlanData) -> (PlanData, [u8; 32], Vec<u8>) {
        let award = crate::plan_wash::washed(plan);
        let m = crate::plan::marker(&award);
        let blob = deflate_at(&crate::plan_keep::encode(&award), flate2::Compression::none());
        assert!(crate::plan_copy::checked(&blob, m).is_some(), "the loose award passes the check");
        assert_ne!(blob, crate::plan_keep::deflate(&crate::plan_keep::encode(&award)).into_vec(), "a re-encode changes it");
        (award, m, blob)
    }
}
