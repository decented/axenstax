//! Tier 3 S6a step F2b — the keep at the export funnel (decision 2): the author preflight reads each kept
//! blob under the Plan store's 16 MiB bound and without the marker check; then every kept body is checked
//! as at use and written again from its decoded form, and one that fails goes with its bindings; `None`
//! stays `None`. Worlds leave through the real funnel both ways: a folder export
//! (`native_world_io::export_world_native`) and a raw re-export of an archive's `WorldSave` without the
//! world being opened (`world_archive::strip_secret_from_archive`, the web's backup and profile path). They
//! come back through the real importer (`import_world_native`) and are opened by `GameServer::initial_load`.
//! A copy is looked up through `plan_copy::body_for` (taking one is step F3).

use super::plan_keep::{build, design, link};
use super::plan_keep_budget::{site, try_auto, wall};
use super::plan_keep_save::{as_footer_76, blob, fresh, hut, old_row, reopen, saved, write_saved};
use crate::block;
use crate::native_world_io::{export_world_native, import_world_native};
use crate::plan::{self, marker, ArchitectPlaqueData, BuildStartError, PlanData};
use crate::plan_copy::body_for;
use crate::plan_keep::{self, ShareForTest};
use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
use crate::plan_wash::{award_shipped, washed, MAX_KEEPABLE_BYTES};
use crate::save::{WorldSave, WorldsRootGuard};
use crate::world::World;
use crate::world_archive::{pack_world, strip_secret_from_archive, unpack_world};
use crate::world_export::PLAN_AUTHOR_REFUSAL;
use std::io::Read;

type Cell = (i32, i32, i32);
const Y: i32 = 64;
const MIB16: usize = crate::action_capacity::MAX_PRIVATE_BODY_BYTES;

fn npub() -> String {
    crate::world_export::tests::key_npub()
}

/// The owner's own persistence blob of the saved world `name` (what the web keeps in IndexedDB): the
/// folder's save packed as it is, with no export rule run.
fn own_blob(name: &str) -> Vec<u8> {
    let meta = crate::save::load_world_meta(name);
    let mut scratch = World::new();
    let (save, _) = crate::save::load_world(name, &mut scratch).expect("the world loads");
    pack_world(&meta, &save, &scratch, &[]).expect("packs")
}

/// An archive's `world.dat` bytes, as the tar holds them.
fn world_dat_member(archive: &[u8]) -> Vec<u8> {
    let tar = crate::save::read_bounded(flate2::read::GzDecoder::new(archive), crate::save::MAX_IMPORT_DECOMPRESSED_BYTES)
        .expect("gunzip");
    for entry in tar::Archive::new(&tar[..]).entries().expect("tar") {
        let mut entry = entry.expect("entry");
        if entry.path().expect("path").to_string_lossy() == "world.dat" {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("read");
            return bytes;
        }
    }
    panic!("no world.dat in the archive");
}

/// An archive's `WorldSave`, through the real unpacker.
fn archived(archive: &[u8]) -> WorldSave {
    unpack_world(archive, &mut World::new()).expect("unpacks").1
}

/// Both ways out: the folder export of `name`, and the raw re-export of its owner blob.
fn both_ways(name: &str) -> [(&'static str, Result<Vec<u8>, String>); 2] {
    [("folder export", export_world_native(name)), ("raw re-export", strip_secret_from_archive(&own_blob(name)))]
}

/// Replace the blob stored under `m` in the saved world `name` (its binding is kept).
fn store_in_save(name: &str, m: [u8; 32], body: Vec<u8>) {
    let mut s = saved(name);
    let keep = s.plan_keep.as_mut().expect("a keep");
    keep.bodies.iter_mut().find(|b| b.marker == m).expect("the body is kept").body = body;
    write_saved(name, &s);
}

/// A plan with a long lineage whose washed form encodes just inside 1 MiB (as F2a's long-lineage test).
fn just_inside_one_mib(name: &str) -> PlanData {
    let mut p = design(name, 2);
    let own = p.derivation_chain[0].clone();
    let ancestor = |k: u32| link("", { let mut x = [9; 32]; x[..4].copy_from_slice(&k.to_le_bytes()); x });
    p.derivation_chain = (0..16_000u32).map(ancestor).chain([own]).collect();
    while crate::plan_wash::encoded_len(&washed(&p)) > MAX_KEEPABLE_BYTES {
        let over = crate::plan_wash::encoded_len(&washed(&p)) - MAX_KEEPABLE_BYTES;
        p.derivation_chain.drain(..(over / 80).max(1) as usize);
    }
    assert!(crate::plan_wash::encoded_len(&washed(&p)) > MAX_KEEPABLE_BYTES - 200);
    p
}

/// `award` with an author and its name padded so its store encoding is exactly `len` bytes.
fn authored_of_length(award: &PlanData, len: usize) -> Vec<u8> {
    let mut body = award.clone();
    body.author_npub = npub();
    body.name.clear();
    let base = bincode::serialized_size(&body).unwrap() as usize;
    body.name = "x".repeat(len - base);
    let encoded = plan_keep::encode(&body);
    assert_eq!(encoded.len(), len);
    plan_keep::deflate(&encoded).into_vec()
}

/// A deflate stream of `bytes` at `level` (another compressor than the engine's default).
fn deflate_at(bytes: &[u8], level: flate2::Compression) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), level);
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

/// A plaque cell's binding and its body are gone from a saved keep.
fn assert_gone(keep: &SavedPlanKeep, m: [u8; 32], what: &str) {
    assert!(keep.bodies.iter().all(|b| b.marker != m), "{what}: the body is gone");
    assert!(keep.plaques.iter().all(|p| p.marker != m), "{what}: and every binding to it");
}

// ── `None` and the round trip ───────────────────────────────────────

/// Native export and web raw re-export of a save whose `plan_keep` is `None` (written before field 65):
/// the archive still says `None`, under the current footer, and the imported Starter Hut plaque copies
/// (the importer's first open migrates it).
#[test]
fn an_old_save_exported_before_its_first_new_save_is_still_migrated_by_its_importer() {
    let _g = WorldsRootGuard::new("keep-export-none");
    let cell = (6, Y + 1, 6);
    let mut h = fresh("old");
    old_row(&mut h.server.world, cell, ArchitectPlaqueData::from_plan(&hut()));
    h.server.try_save().unwrap();
    drop(h);
    as_footer_76("old");
    assert_eq!(saved("old").plan_keep, None, "an old save");
    for (way, archive) in both_ways("old") {
        let archive = archive.unwrap_or_else(|e| panic!("{way}: {e}"));
        let (_, version) = crate::save_format::split_save_footer(&world_dat_member(&archive));
        assert_eq!(version, Some(crate::save_format::SAVE_FORMAT_VERSION), "{way}: the current footer");
        assert_eq!(archived(&archive).plan_keep, None, "{way}: still None");
        let name = import_world_native(&archive).expect("imports");
        let mut back = reopen(&name);
        assert_eq!(body_for(&mut back.server.world, cell), Ok(award_shipped(&hut())), "{way}: migrated by its importer");
    }
}

/// A world with built plaques is exported; the archive's `world.dat` holds each binding and the engine's
/// own encoding of each body, and a copy works in the imported world.
#[test]
fn an_exported_world_keeps_its_plans_and_a_copy_works_after_import() {
    let _g = WorldsRootGuard::new("keep-export-round-trip");
    let (a, b) = (design("Exported A", 3), wall("Exported B"));
    let mut h = fresh("w");
    let ca = build(&mut h, &a, (6, Y, 6));
    let cb = build(&mut h, &b, site(1));
    h.server.try_save().unwrap();
    drop(h);
    for (way, archive) in both_ways("w") {
        let archive = archive.unwrap_or_else(|e| panic!("{way}: {e}"));
        let keep = archived(&archive).plan_keep.expect("Some");
        for (cell, plan) in [(ca, &a), (cb, &b)] {
            let award = washed(plan);
            let m = marker(&award);
            assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == cell && p.marker == m && !p.generated), "{way}: the binding");
            assert_eq!(keep.bodies.iter().find(|k| k.marker == m).map(|k| &k.body), Some(&blob(&award)), "{way}: the body");
        }
        let name = import_world_native(&archive).expect("imports");
        let mut back = reopen(&name);
        assert_eq!(body_for(&mut back.server.world, ca), Ok(washed(&a)), "{way}: a copy after import");
        assert_eq!(super::plan_copy::copy_taken(&mut back.server.world, ca, way), crate::plan_copy::handed_unmarked(&washed(&a)), "{way}: taken after import");
        assert_eq!(body_for(&mut back.server.world, cb), Ok(washed(&b)), "{way}: and the other");
    }
}

// ── The author preflight ────────────────────────────────────────────

/// Each case is stored under the marker the body had before it was changed (so a preflight that decodes
/// through the marker check sees nothing), through folder export and raw re-export: an author in a kept
/// body; an author in an inherited link of one; an award just inside 1 MiB whose added author takes it past
/// 1 MiB; a decodable, author-bearing body of exactly 16 MiB. Each refuses with the existing message and
/// packs nothing. A blob that does not decode at all, and an author-bearing body one byte over 16 MiB, are
/// not Plans: each is removed with its bindings and the export succeeds.
#[test]
fn export_refuses_a_keep_that_holds_an_author() {
    let _g = WorldsRootGuard::new("keep-export-author");
    let mut parented = design("Parented", 3);
    parented.derivation_chain.insert(0, link("Parent", [7; 32]));
    let long = just_inside_one_mib("Long Authored");
    type Spoil = Box<dyn Fn(&PlanData) -> Vec<u8>>;
    let refused: Vec<(&str, PlanData, Spoil)> = vec![
        ("an author in a kept body", design("Authored", 3), Box::new(|award: &PlanData| {
            let mut body = award.clone();
            body.author_npub = npub();
            blob(&body)
        })),
        ("an author in an inherited link", parented, Box::new(|award: &PlanData| {
            let mut body = award.clone();
            assert!(body.derivation_chain.len() > 1);
            body.derivation_chain[0].author_npub = npub();
            blob(&body)
        })),
        ("an award just inside 1 MiB, past it with its author", long, Box::new(|award: &PlanData| {
            let mut body = award.clone();
            body.author_npub = npub();
            assert!(crate::plan_wash::encoded_len(&body) > MAX_KEEPABLE_BYTES, "the author takes it past 1 MiB");
            blob(&body)
        })),
        ("a body of exactly 16 MiB", design("Sixteen", 3), Box::new(|award: &PlanData| authored_of_length(award, MIB16))),
    ];
    for (i, (what, plan, spoil)) in refused.into_iter().enumerate() {
        let name = format!("refused-{i}");
        let mut h = fresh(&name);
        build(&mut h, &plan, (6, Y, 6));
        h.server.try_save().unwrap();
        drop(h);
        let award = washed(&plan);
        store_in_save(&name, marker(&award), spoil(&award));
        for (way, result) in both_ways(&name) {
            assert_eq!(result, Err(PLAN_AUTHOR_REFUSAL.to_string()), "{what}, {way}: refused, nothing packed");
        }
    }

    let removed: Vec<(&str, Spoil)> = vec![
        ("a blob that does not decode", Box::new(|_: &PlanData| plan_keep::deflate(b"not a plan at all").into_vec())),
        ("a body one byte over 16 MiB", Box::new(|award: &PlanData| authored_of_length(award, MIB16 + 1))),
    ];
    for (i, (what, spoil)) in removed.into_iter().enumerate() {
        let name = format!("removed-{i}");
        let (plan, other) = (design(&format!("Spoilt {i}"), 3), design(&format!("Sound {i}"), 3));
        let mut h = fresh(&name);
        let cell = build(&mut h, &plan, (6, Y, 6));
        let kept = build(&mut h, &other, (20, Y, 6));
        h.server.try_save().unwrap();
        drop(h);
        let m = marker(&washed(&plan));
        store_in_save(&name, m, spoil(&washed(&plan)));
        for (way, result) in both_ways(&name) {
            let archive = result.unwrap_or_else(|e| panic!("{what}, {way}: the export goes on: {e}"));
            let keep = archived(&archive).plan_keep.expect("Some");
            assert_gone(&keep, m, &format!("{what}, {way}"));
            assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == kept), "{what}, {way}: the sound binding stays");
            let name = import_world_native(&archive).expect("imports");
            let mut back = reopen(&name);
            assert_eq!(body_for(&mut back.server.world, cell), Err(crate::plan_copy::CopyRefusal::NotKept));
            assert_eq!(body_for(&mut back.server.world, kept), Ok(washed(&other)), "{what}, {way}: the other copies");
        }
    }
}

// ── The rewrite ─────────────────────────────────────────────────────

/// An archive re-exported without the world being opened: an authorless body with a typed title, an
/// unsound one, an undecodable blob, an award whose deflated stream is followed by a sentinel, and an award
/// whose inflated payload carries a sentinel after its encoding (under its true marker) are all gone with
/// their bindings. Several valid awards stored by a tighter compressor, which fit the injected share on the
/// way in and pass it once rewritten, all survive, the imported plaques copy, and admission counts the
/// rewritten lengths (the recorded exception). A valid award deflated another way, at another level,
/// survives as the engine's own encoding of it, not the bytes that came in.
#[test]
fn re_exporting_a_raw_archive_rewrites_every_kept_body_and_removes_what_is_not_keepable() {
    let _g = WorldsRootGuard::new("keep-export-rewrite");
    // Valid awards re-stored by a tighter compressor, in their own world.
    let tight: Vec<PlanData> = (0..3).map(|i| just_inside_one_mib(&format!("Tight {i}"))).collect();
    let mut h = fresh("raw");
    let tight_cells: Vec<Cell> = tight.iter().enumerate().map(|(i, p)| build(&mut h, p, (6 + 8 * i as i32, Y, 6))).collect();
    h.server.try_save().unwrap();
    drop(h);
    let mut s = saved("raw");
    let keep = s.plan_keep.as_mut().unwrap();
    let (mut tight_in, mut tight_out) = (0u64, 0u64);
    for p in &tight {
        let award = washed(p);
        let best = deflate_at(&plan_keep::encode(&award), flate2::Compression::best());
        tight_in += best.len() as u64;
        tight_out += blob(&award).len() as u64;
        keep.bodies.iter_mut().find(|b| b.marker == marker(&award)).unwrap().body = best;
    }
    assert!(tight_in < tight_out, "the tighter compressor is tighter ({tight_in} against {tight_out})");
    write_saved("raw", &s);
    // The share: room for the tight bytes and one small design C, so C is admitted in the source world.
    let c = design("Candidate C", 3);
    let cost_c = plan_keep::deflate(&plan_keep::encode(&washed(&c))).len() as u64;
    let _share = ShareForTest::set(tight_in + cost_c);
    assert_eq!(try_auto(&mut reopen("raw"), &c, site(4)), Ok(site(4)), "C fits in the source world");

    // What is not keepable, each under its own marker and bound at a cell of its own.
    let mut typed = washed(&design("Typed", 3));
    typed.name = "A title someone typed".into();
    let mut unsound = design("Unsound", 3);
    unsound.cells.push(plan::CapturedCell { rx: 9, ry: 0, rz: 0, block_id: block::STONE, meta: 0 });
    let unsound = washed(&unsound);
    let stream_award = washed(&design("Stream Sentinel", 3));
    let mut after_stream = blob(&stream_award);
    after_stream.extend_from_slice(b"SENTINEL");
    let payload_award = washed(&design("Payload Sentinel", 3));
    let mut payload = plan_keep::encode(&payload_award);
    payload.extend_from_slice(b"SENTINEL");
    let bad: Vec<(&str, [u8; 32], Vec<u8>)> = vec![
        ("an authorless body with a typed title", marker(&typed), blob(&typed)),
        ("an unsound body", marker(&unsound), blob(&unsound)),
        ("an undecodable blob", [0xAB; 32], plan_keep::deflate(b"junk").into_vec()),
        ("a sentinel after the deflated stream", marker(&stream_award), after_stream),
        ("a sentinel after the inflated payload, under the true marker", marker(&payload_award), plan_keep::deflate(&payload).into_vec()),
    ];
    let mut s = saved("raw");
    let keep = s.plan_keep.as_mut().unwrap();
    for (i, (_, m, body)) in bad.iter().enumerate() {
        keep.bodies.push(SavedKeptPlan { marker: *m, body: body.clone() });
        keep.plaques.push(SavedPlaquePlan { x: 60 + i as i32, y: Y + 1, z: 60, marker: *m, generated: false });
    }
    keep.bodies.sort_by_key(|k| k.marker);
    keep.plaques.sort_by_key(|p| (p.x, p.y, p.z));
    write_saved("raw", &s);

    let archive = strip_secret_from_archive(&own_blob("raw")).expect("re-exports");
    let out = archived(&archive).plan_keep.expect("Some");
    for (what, m, _) in &bad {
        assert_gone(&out, *m, what);
    }
    for (p, cell) in tight.iter().zip(&tight_cells) {
        let award = washed(p);
        assert_eq!(out.bodies.iter().find(|b| b.marker == marker(&award)).map(|b| &b.body), Some(&blob(&award)), "rewritten");
        assert!(out.plaques.iter().any(|q| (q.x, q.y, q.z) == *cell), "its binding survives");
    }
    let name = import_world_native(&archive).expect("imports");
    let mut back = reopen(&name);
    for (cell, p) in tight_cells.iter().zip(&tight) {
        assert_eq!(body_for(&mut back.server.world, *cell).as_ref(), Ok(&washed(p)), "the imported plaque copies");
    }
    assert_eq!(try_auto(&mut back, &c, site(4)), Err(BuildStartError::KeepFull), "admission counts the rewritten lengths");

    // A valid award deflated another way survives as the engine's own encoding of it.
    let fast = design("Deflated Fast", 3);
    let mut h = fresh("fast");
    build(&mut h, &fast, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let award = washed(&fast);
    let fast_in = deflate_at(&plan_keep::encode(&award), flate2::Compression::fast());
    assert_ne!(fast_in, blob(&award), "deflated another way");
    store_in_save("fast", marker(&award), fast_in);
    let out = archived(&strip_secret_from_archive(&own_blob("fast")).expect("re-exports")).plan_keep.expect("Some");
    assert_eq!(
        out.bodies.iter().find(|b| b.marker == marker(&award)).map(|b| &b.body),
        Some(&blob(&award)),
        "the engine's own encoding, not the bytes that came in"
    );
}

/// Review of S6a, finding 3 — export reads a repeated marker as restore does: a damaged blob for M followed
/// by the valid award for M. Opening the world copies the award; the folder export and the raw re-export
/// both keep M bound, with one body under it, the valid one.
#[test]
fn a_repeated_marker_keeps_its_later_body_on_open_and_on_both_exports() {
    let _g = WorldsRootGuard::new("keep-export-repeat");
    let plan = design("Repeated", 3);
    let mut h = fresh("rep");
    let cell = build(&mut h, &plan, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let award = washed(&plan);
    let m = marker(&award);
    let mut s = saved("rep");
    let keep = s.plan_keep.as_mut().unwrap();
    let at = keep.bodies.iter().position(|b| b.marker == m).expect("kept");
    keep.bodies.insert(at, SavedKeptPlan { marker: m, body: plan_keep::deflate(b"damaged").into_vec() });
    write_saved("rep", &s);
    for (way, result) in both_ways("rep") {
        let out = archived(&result.expect("exports")).plan_keep.expect("Some");
        let under_m: Vec<&Vec<u8>> = out.bodies.iter().filter(|b| b.marker == m).map(|b| &b.body).collect();
        assert_eq!(under_m, vec![&blob(&award)], "{way}: one body under M, the valid one");
        assert!(out.plaques.iter().any(|p| (p.x, p.y, p.z) == cell && p.marker == m), "{way}: M stays bound");
    }
    assert_eq!(body_for(&mut reopen("rep").server.world, cell), Ok(award), "open: the later body wins");
}

/// Review 2 of S6a (finding: raw export could resurrect the losing Plan at a repeated plaque cell). One cell
/// holds two saved rows: first the valid award A, then a damaged body B; a second plaque binds A. Export
/// resolves the repeated cell exactly as the open does (the later row wins) before it drops the damaged
/// body, so the cell is unbound, never handed back to A's earlier row. The open, both exports and the
/// reopen of each imported export agree: the cell sells nothing, and the other plaque still sells A, once.
#[test]
fn a_repeated_cell_whose_later_row_names_a_damaged_body_sells_nothing_on_open_export_and_reopen() {
    let _g = WorldsRootGuard::new("keep-export-repeat-cell");
    let (pa, pb) = (design("Cell A", 3), design("Cell B", 2));
    let mut h = fresh("dup");
    let cell = build(&mut h, &pa, (6, Y, 6));
    let other = build(&mut h, &pa, (20, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (a, mb) = (washed(&pa), marker(&washed(&pb)));
    let ma = marker(&a);
    let mut s = saved("dup");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: mb, body: plan_keep::deflate(b"damaged").into_vec() });
    let at = keep.plaques.iter().position(|p| (p.x, p.y, p.z) == cell).expect("A's row at the cell");
    assert_eq!(keep.plaques[at].marker, ma);
    keep.plaques.insert(at + 1, SavedPlaquePlan { x: cell.0, y: cell.1, z: cell.2, marker: mb, generated: false });
    write_saved("dup", &s);
    let check = |name: &str, way: &str| {
        let mut back = reopen(name);
        let w = &mut back.server.world;
        assert_eq!(w.plan_keep.binding(cell), None, "{way}: the cell is unbound");
        assert_eq!(body_for(w, cell), Err(crate::plan_copy::CopyRefusal::NotKept), "{way}: the cell sells nothing");
        assert_eq!(body_for(w, other), Ok(a.clone()), "{way}: the other plaque sells A");
        assert_eq!(w.plan_keep.bindings().filter(|(_, p)| p.marker == ma).count(), 1, "{way}: A is bound once");
    };
    check("dup", "open");
    for (way, result) in both_ways("dup") {
        let archive = result.expect("exports");
        let out = archived(&archive).plan_keep.expect("Some");
        assert!(out.plaques.iter().all(|p| (p.x, p.y, p.z) != cell), "{way}: no row at the cell");
        assert_eq!(out.plaques.iter().filter(|p| p.marker == ma).count(), 1, "{way}: A bound once");
        assert_gone(&out, mb, way);
        check(&import_world_native(&archive).expect("imports"), way);
    }
}

/// Review 2 of S6a (washed at rest, the import routes): the owner's own blob of a world whose keep holds an
/// author's npub in a body's derivation link (its title canonical), as the console's "Pull to edit" hands it
/// over byte for byte, is imported as a `.axeworld` and as an `.axeprofile` world. Each lands with no byte of
/// the npub in its `world.dat`, the authored body and binding gone, and the built award still copying.
#[test]
fn an_archive_import_washes_an_author_out_of_the_keep_before_it_writes() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has};
    let _g = WorldsRootGuard::new("keep-import-washes");
    let npub = npub();
    let plan = design("Imported Good", 3);
    let mut h = fresh("src");
    let good = build(&mut h, &plan, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (_, am, ablob) = author_in_a_link(&npub);
    let ac = (20, Y + 1, 6);
    let mut s = saved("src");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: am, body: ablob });
    keep.plaques.push(SavedPlaquePlan { x: ac.0, y: ac.1, z: ac.2, marker: am, generated: false });
    write_saved("src", &s);
    let archive = own_blob("src");
    assert!(has(&world_dat_member(&archive), npub.as_bytes()), "the archive holds the npub");
    let routes = [
        (".axeworld", import_world_native(&archive).expect("imports")),
        (".axeprofile world", crate::native_world_io::import_profile_world(&archive, "from-profile").expect("imports").0),
    ];
    for (way, name) in routes {
        let dat = std::fs::read(crate::save::world_dir(&name).join("world.dat")).unwrap();
        assert!(!has(&dat, npub.as_bytes()), "{way}: no byte of the npub");
        let keep = saved(&name).plan_keep.expect("Some");
        assert_gone(&keep, am, way);
        assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == good), "{way}: the award stays bound");
        assert_eq!(body_for(&mut reopen(&name).server.world, good), Ok(washed(&plan)), "{way}: and copies");
    }
}
