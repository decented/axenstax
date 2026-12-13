//! Tier 3 S11 step H1b — the two Plan tables (`plan_makers`, field 66; `plan_marks`, field 67): a local
//! capture's mark and maker row, Save As ancestors, the table cap, save, the sleeping world, the digest,
//! export, import and handover (decisions 2, 3, 15; T2, T7, T9).

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::plan_keep_save::{fresh, open_as, reopen, saved, write_saved};
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::{Item, ItemStack};
use crate::persona_store::Owner;
use crate::plan::{self, CommitResult, PendingCapture, PlanData, MARKED_PLAN_VERSION};
use crate::plan_keep::KeepRole;
use crate::plan_mark::{self, Mark, MarkKey};
use crate::plan_tables::{self, DesignHash, Drew, MakerRow, MarkRow, SavedTable, MAX_ANCESTORS, MAX_TABLE_BYTES};
use crate::plan_wash::design_hash;
use crate::save::{WorldMeta, WorldsRootGuard};
use crate::world::{FaceAttachment, World};

const Y: i32 = 70;

/// A fresh, empty data root for secrets files.
pub(crate) fn root(tag: &str) -> PathBuf {
    let mut n = [0u8; 8];
    getrandom::fill(&mut n).unwrap();
    let root = std::env::temp_dir().join(format!("axenstax-plan-tables-{tag}-{}-{}", std::process::id(), hex::encode(n)));
    std::fs::create_dir_all(&root).unwrap();
    root
}

pub(super) fn files_under(dir: &std::path::Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().map(|e| if e.path().is_dir() { files_under(&e.path()) } else { 1 }).sum()
}

/// A persona's x-only key, from a local key pair.
pub(crate) fn persona() -> [u8; 32] {
    nostr::Keys::generate().public_key().to_bytes()
}

pub(super) fn npub_of(pk: &[u8; 32]) -> AuthorKey {
    let npub = crate::hosted_server::verified_npub(Some(*pk)).unwrap();
    assert!(npub.starts_with("npub1"), "the bech32 form");
    AuthorKey::Npub(npub)
}

/// Paper laid on a floor of `n` tiles at `x0`, with `top` built on each: the same `top` and `n` anywhere is
/// the same shape (cells are relative).
pub(super) fn lay(w: &mut World, x0: i32, n: i32, top: block::BlockId) -> PendingCapture {
    for x in x0..x0 + n {
        w.set_block(x, Y, 0, block::STONE);
        w.set_face_attachment((x, Y, 0), crate::mesh::Face::Top.index(), FaceAttachment::BlueprintBlank);
        w.set_block(x, Y + 1, 0, top);
    }
    let candidate = plan::capture(w, (x0, Y, 0), "survival").expect("a capture");
    PendingCapture { candidate, parent_match: None, mark_as_derivative: false }
}

/// Commit `pending` as `GameState::confirm_capture` commits a local seat's capture.
pub(super) fn commit(
    w: &mut World,
    inv: &mut crate::inventory::Inventory,
    mut pending: PendingCapture,
    parent: Option<&PlanData>,
    root: &std::path::Path,
    owner: Owner,
) -> CommitResult {
    let result = plan_tables::commit_capture(w, inv, &mut pending, parent, true, root, owner);
    assert!(result.plan_inserted, "the Plan is in the bag");
    result
}

/// [`capture`] of a row `n` long: each (`n`, `top`) is a design of its own.
pub(crate) fn capture_row(w: &mut World, x0: i32, n: i32, top: block::BlockId, root: &std::path::Path, owner: Owner) -> PlanData {
    let pending = lay(w, x0, n, top);
    commit(w, &mut crate::inventory::Inventory::new_client(), pending, None, root, owner).committed_plan
}

/// A capture of a fresh shape at `x0`, by `owner`.
pub(crate) fn capture(w: &mut World, x0: i32, top: block::BlockId, root: &std::path::Path, owner: Owner) -> PlanData {
    let pending = lay(w, x0, 2, top);
    commit(w, &mut crate::inventory::Inventory::new_client(), pending, None, root, owner).committed_plan
}

/// The mark row of `plan`'s mark, and that it checks out against the Plan's own design hash.
pub(super) fn checked_row<'a>(w: &'a World, plan: &PlanData) -> &'a MarkRow {
    let key = plan.mark.expect("the Plan is marked");
    let row = w.plan_tables.marks.get(&key).expect("its mark row");
    assert_eq!(row.design_hash, design_hash(plan), "the row holds the Plan's design hash");
    assert!(plan_mark::verify_mark(&row.mark(key), &row.design_hash), "the mark checks out");
    row
}

pub(super) fn makers_in(t: &Option<SavedTable>) -> BTreeMap<DesignHash, MakerRow> {
    t.as_ref().map(|t| bincode::deserialize(&t.rows).unwrap()).unwrap_or_default()
}

pub(super) fn marks_in(t: &Option<SavedTable>) -> BTreeMap<MarkKey, MarkRow> {
    t.as_ref().map(|t| bincode::deserialize(&t.rows).unwrap()).unwrap_or_default()
}

fn table<T: serde::Serialize>(rows: &T) -> Option<SavedTable> {
    Some(SavedTable { rows: bincode::serialize(rows).unwrap() })
}

// ── Capture ─────────────────────────────────────────────────────────

/// T7, decision 5 — a signed-out seat's capture is a version-2 Plan with a fresh mark that checks out, its
/// design's maker row records the capture as anonymous, and no secret is written anywhere; a signed-in seat
/// records its persona's npub and keeps its secret. Every seat but the signed-in one captures signed out.
#[test]
fn a_signed_out_capture_gets_a_mark_and_records_the_seat() {
    let dir = root("signed-out");
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::SignedOut);
    assert_eq!(p.version, MARKED_PLAN_VERSION);
    let row = checked_row(&w, &p);
    assert!(row.ancestors.is_empty());
    assert_eq!(w.plan_tables.makers[&design_hash(&p)].drew, Some(Drew::Anonymous), "the seat's capture is recorded");
    assert!(w.plan_tables.makers[&design_hash(&p)].holds.is_empty());
    assert_eq!(files_under(&dir), 0, "a signed-out capture keeps no secret");
    assert_eq!(plan_tables::seat_owner(1), Owner::SignedOut, "a split-screen seat captures signed out");

    let pk = persona();
    let q = capture(&mut w, 10, block::OAK_PLANKS, &dir, Owner::Persona(pk));
    checked_row(&w, &q);
    assert_eq!(w.plan_tables.makers[&design_hash(&q)].drew, Some(Drew::Key(npub_of(&pk))));
    let secrets = plan_mark::MarkSecrets::load(&plan_mark::secrets_path(&dir, &pk));
    assert!(secrets.secret_for(&q.mark.unwrap()).is_some(), "a signed-in capture keeps its secret");
}

/// T1, T2 — two identical bodies (two captures of one shape) carry different marks; each item keeps its own
/// mark key through developing in the sun and a reload, and each mark still checks out (the design hash does
/// not cover the develop state).
#[test]
fn identical_bodies_with_different_marks_survive_develop_and_reload() {
    let _g = WorldsRootGuard::new("plan-tables-develop");
    let dir = root("develop");
    let mut h = fresh("w");
    let a = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::SignedOut);
    let b = capture(&mut h.server.world, 10, block::STONE, &dir, Owner::SignedOut);
    assert_eq!(design_hash(&a), design_hash(&b), "one shape");
    assert_ne!(a.mark, b.mark, "two marks");
    // Laid in the open, a tick from developing.
    let cells = [(30, 90, 30), (34, 90, 30)];
    for (plan, &at) in [&a, &b].into_iter().zip(&cells) {
        let mut laid = plan.clone();
        laid.develop_state = plan::DevelopState::Latent { exposure_ticks: plan::DEVELOP_THRESHOLD_TICKS - 1 };
        let w = &mut h.server.world;
        w.set_block(at.0, at.1, at.2, block::STONE);
        w.set_sky_light_at(at.0, at.1 + 1, at.2, 15);
        w.set_face_attachment(at, crate::mesh::Face::Top.index(), FaceAttachment::Blueprint(Box::new(laid)));
    }
    let flipped: usize = (0..3).map(|_| crate::latent_print::tick_develop_attachments(&mut h.server.world, 12_000).len()).sum();
    assert_eq!(flipped, 2, "both developed");
    h.server.try_save().unwrap();
    let back = reopen("w");
    for (plan, &at) in [&a, &b].into_iter().zip(&cells) {
        let att = back.server.world.face_attachment_at(at, crate::mesh::Face::Top.index()).expect("still laid");
        let Item::Plan(p) = crate::blueprint_attach::recovered_item_for(att) else { panic!("a Plan") };
        assert_eq!(p.develop_state, plan::DevelopState::Developed);
        assert_eq!(p.mark, plan.mark, "the developed, reloaded item keeps its own mark key");
        checked_row(&back.server.world, &p);
    }
    assert_eq!(back.server.world.plan_tables.marks.len(), 2);
}

/// Decisions 2, 3 and 7 — two captures of one shape keep separate marks and separate claims: two rows in
/// `plan_marks`, one maker row whose `drew` is the first capture's (a later, signed-in capture never
/// overwrites it), and a claim of the second mark binds that mark alone (the first, made signed out, cannot
/// be claimed by anyone); all as they were after a reload, and no challenge is saved.
#[test]
fn two_captures_of_one_shape_keep_separate_marks_and_claims_after_reload() {
    let _g = WorldsRootGuard::new("plan-tables-two");
    let dir = root("two");
    let mut h = fresh("w");
    let pk = persona();
    let a = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::SignedOut);
    let b = capture(&mut h.server.world, 10, block::STONE, &dir, Owner::Persona(pk));
    let hash = design_hash(&a);
    assert_eq!(hash, design_hash(&b));
    assert_ne!(a.mark, b.mark);
    // The claims half (H2).
    let w = &mut h.server.world;
    crate::plan_claim::claim_as_local_seat(w, &dir, Owner::Persona(pk), b.mark.unwrap(), hash).expect("b's mark is shown as the persona's");
    assert_eq!(
        crate::plan_claim::claim_as_local_seat(w, &dir, Owner::Persona(pk), a.mark.unwrap(), hash),
        Err(crate::plan_claim::ClaimRefusal::NotYours),
        "a mark made signed out has no kept secret"
    );
    let before = (h.server.world.plan_tables.makers.clone(), h.server.world.plan_tables.marks.clone());
    assert_eq!(before.0.len(), 1, "one design");
    assert_eq!(before.0[&hash].drew, Some(Drew::Anonymous), "drew is the first capture's, never overwritten");
    assert_eq!(before.0[&hash].holds, BTreeMap::from([(b.mark.unwrap(), npub_of(&pk))]), "the claim binds b's mark alone");
    assert_eq!(before.1.len(), 2, "two marks");
    h.server.try_save().unwrap();
    let back = reopen("w");
    assert_eq!(back.server.world.plan_tables.makers, before.0);
    assert_eq!(back.server.world.plan_tables.marks, before.1);
    assert_eq!(back.server.world.plan_tables.desk.open_count(), 0, "no challenge is saved");
    checked_row(&back.server.world, &a);
    checked_row(&back.server.world, &b);
}

/// R-H1a-2, decision 3, T9 — a Save As child is a new capture with its own mark, and its row carries the
/// parent's ancestors then the parent's own (design hash, mark); at most 32 generations, the oldest dropped.
#[test]
fn save_as_appends_the_parents_mark_and_keeps_32_generations() {
    let dir = root("save-as");
    let mut w = World::new();
    let parent = capture(&mut w, 0, block::STONE, &dir, Owner::SignedOut);
    let parent_mark = checked_row(&w, &parent).mark(parent.mark.unwrap());
    let mut child = lay(&mut w, 10, 3, block::STONE);
    child.mark_as_derivative = true;
    let child = commit(&mut w, &mut crate::inventory::Inventory::new(), child, Some(&parent), &dir, Owner::SignedOut).committed_plan;
    assert_ne!(child.mark, parent.mark, "the child's own mark");
    assert_eq!(checked_row(&w, &child).ancestors, vec![Some((design_hash(&parent), parent_mark))]);
    // A parent that already carries 32 generations: the child keeps the newest 32, the parent's last.
    let fake = |i: u8| Some(([i; 32], Mark { key: MarkKey([i; 32]), sig: [i; 64] }));
    let full: Vec<_> = (1..=MAX_ANCESTORS as u8).map(fake).collect();
    w.plan_tables.marks.get_mut(&parent.mark.unwrap()).unwrap().ancestors = full.clone();
    let mut grandchild = lay(&mut w, 20, 4, block::STONE);
    grandchild.mark_as_derivative = true;
    let g = commit(&mut w, &mut crate::inventory::Inventory::new(), grandchild, Some(&parent), &dir, Owner::SignedOut).committed_plan;
    let got = &checked_row(&w, &g).ancestors;
    assert_eq!(got.len(), MAX_ANCESTORS);
    assert_eq!(got[..MAX_ANCESTORS - 1], full[1..], "the oldest went");
    assert_eq!(got[MAX_ANCESTORS - 1], Some((design_hash(&parent), parent_mark)));
    // An unmarked parent is a `None` generation.
    let mut unmarked = parent.clone();
    unmarked.mark = None;
    let mut c = lay(&mut w, 30, 5, block::STONE);
    c.mark_as_derivative = true;
    let c = commit(&mut w, &mut crate::inventory::Inventory::new(), c, Some(&unmarked), &dir, Owner::SignedOut).committed_plan;
    assert_eq!(checked_row(&w, &c).ancestors, vec![None]);
}

/// S6b — a joined client's world keeps no table: its capture is a version-2 Plan with no mark, and no row
/// and no secret are written.
#[test]
fn a_joined_capture_writes_no_maker_row() {
    let dir = root("joined");
    let mut w = World::new();
    w.plan_keep.set_role(KeepRole::Off);
    let mut pending = lay(&mut w, 0, 2, block::STONE);
    let mut inv = crate::inventory::Inventory::new();
    let r = plan_tables::commit_capture(&mut w, &mut inv, &mut pending, None, false, &dir, Owner::Persona(persona()));
    assert!(r.plan_inserted);
    assert_eq!((r.committed_plan.version, r.committed_plan.mark), (MARKED_PLAN_VERSION, None));
    assert!(w.plan_tables.makers.is_empty() && w.plan_tables.marks.is_empty());
    assert_eq!(files_under(&dir), 0);
    assert_eq!(plan_tables::capture_makers(&w), None);
    assert_eq!(plan_tables::capture_marks(&w), None);
}

/// The first fixed-width maker table strictly past `limit`. Measure the map header and one
/// entry once, then check the finished encoding instead of measuring every growing prefix.
pub(crate) fn makers_past(limit: u64, drew: Drew) -> BTreeMap<DesignHash, MakerRow> {
    let mut rows = BTreeMap::new();
    let row = MakerRow { drew: Some(drew), holds: BTreeMap::new() };
    let header = bincode::serialized_size(&rows).unwrap();
    let per = bincode::serialized_size(&([0u8; 32], &row)).unwrap();
    let count = (limit - header) / per + 1;
    for i in 0..u32::try_from(count).unwrap() {
        let mut design = [0u8; 32];
        design[..4].copy_from_slice(&i.to_le_bytes());
        rows.insert(design, row.clone());
    }
    let size = bincode::serialized_size(&rows).unwrap();
    assert_eq!(size, header + count * per);
    assert!(size > limit && size - per <= limit);
    rows
}

/// Pad both tables' combined size to the first whole mark row at or above `target`.
/// A claim fixture already contains its real maker and mark, so count them in the base.
pub(super) fn pad_marks(t: &mut plan_tables::PlanTables, target: u64, tag: u8) -> u64 {
    let row = |k| MarkRow { design_hash: k, sig: [1; 64], ancestors: Vec::new() };
    let base = t.encoded_bytes();
    let per = bincode::serialized_size(&(MarkKey([0; 32]), row([0; 32]))).unwrap();
    let count = (target - base).div_ceil(per);
    for i in 0..u32::try_from(count).unwrap() {
        let mut k = [0u8; 32];
        k[..4].copy_from_slice(&i.to_le_bytes());
        k[31] = tag;
        assert!(t.marks.insert(MarkKey(k), row(k)).is_none());
    }
    let size = t.encoded_bytes();
    assert_eq!(size, base + count * per);
    assert!(size >= target && size - per < target);
    size
}

/// T9 — with both tables at the cap a capture still captures (a version-2 Plan in the bag) but gets no mark
/// and no row, and the world saves and reopens with its full tables as they were.
#[test]
fn a_capture_past_the_table_cap_is_unmarked_and_the_world_still_reopens() {
    let _g = WorldsRootGuard::new("plan-tables-cap");
    let dir = root("cap");
    let mut h = fresh("w");
    let t = &mut h.server.world.plan_tables;
    let size = pad_marks(t, MAX_TABLE_BYTES - 64, 0);
    assert!(size <= MAX_TABLE_BYTES, "the full table still fits");
    let before = (t.makers.clone(), t.marks.clone());
    let pk = persona();
    let p = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    assert_eq!((p.version, p.mark), (MARKED_PLAN_VERSION, None), "captured, unmarked");
    assert!(!crate::plan_mark::secrets_path(&dir, &pk).exists(), "no key was made");
    // H3b-1 (decision 8): the Plan is held, so it is in the persona's folio, unmarked.
    let folio = crate::folio::load(&dir, Owner::Persona(pk));
    assert_eq!(folio.entries().iter().map(|e| e.mark).collect::<Vec<_>>(), vec![None], "in the folio, unmarked");
    assert_eq!(files_under(&dir), 2, "the folio only, and its lock file (S11b, S11-09)");
    assert_eq!(h.server.world.plan_tables.makers, before.0, "no maker row");
    assert_eq!(h.server.world.plan_tables.marks, before.1, "no mark row");
    h.server.try_save().unwrap();
    let back = reopen("w");
    assert_eq!(back.server.world.plan_tables.marks, before.1, "the full table reopens");
    // A few rows fewer and the next capture is marked.
    let mut h = back;
    for _ in 0..4 {
        let first = *h.server.world.plan_tables.marks.keys().next().unwrap();
        h.server.world.plan_tables.marks.remove(&first);
    }
    let q = capture(&mut h.server.world, 10, block::STONE, &dir, Owner::SignedOut);
    checked_row(&h.server.world, &q);
}

/// S11b, S11-11 (T9) — a mark table of one valid row whose ancestors (each one a valid mark too) take it past
/// the 2 MiB cap: the world `w` it was captured in, the captured Plan, and the over-cap table as a save holds it.
fn over_cap_marks(tag: &str) -> (crate::test_harness::TestHost, PlanData, SavedTable) {
    let dir = root(tag);
    let mut h = fresh("w");
    let p = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(persona()));
    let key = p.mark.expect("marked");
    let mut table = h.server.world.plan_tables.marks.clone();
    let row = table.get_mut(&key).unwrap();
    let ancestor = Some((row.design_hash, row.mark(key)));
    let per = bincode::serialized_size(&ancestor).unwrap();
    row.ancestors = vec![ancestor; (MAX_TABLE_BYTES / per + 1) as usize];
    let saved = SavedTable { rows: bincode::serialize(&table).unwrap() };
    assert!(saved.rows.len() as u64 > MAX_TABLE_BYTES, "past the cap");
    (h, p, saved)
}

/// S11b, S11-11 (T9) — an archive arriving from outside whose mark table is past the 2 MiB cap brings no mark
/// table: it is dropped whole before it is decoded or a mark is checked. Control: the same row with its
/// ancestors within bounds arrives, checked.
#[test]
fn an_over_cap_table_in_an_archive_is_dropped_on_import() {
    let _g = WorldsRootGuard::new("plan-tables-over-cap-import");
    let (h, p, over) = over_cap_marks("over-cap-import");
    h.server.try_save().unwrap();
    let meta = WorldMeta::new("w");
    let import = |marks: SavedTable| {
        let mut s = saved("w");
        s.plan_marks = Some(marks);
        let archive = crate::world_archive::pack_world(&meta, &s, &World::new(), &[]).unwrap();
        crate::world_archive::unpack_world_for_import(&archive, &mut World::new()).unwrap().1.plan_marks
    };
    let own = saved("w").plan_marks.expect("the world's own table");
    assert_eq!(import(own.clone()), Some(own), "control: a table within the cap arrives, checked");
    assert_eq!(import(over), None, "a table past the cap is dropped whole");
    assert!(p.mark.is_some());
}

/// S11b, S11-11 (T9) — the checkpoint twin: a save whose tables are past the cap together (a handover's
/// checkpoint member is restored by the same load) opens with both tables empty, and a capture there is
/// marked again. Control: the world's own table, within the cap, reopens with its row.
#[test]
fn an_over_cap_table_in_a_save_is_dropped_on_load() {
    let _g = WorldsRootGuard::new("plan-tables-over-cap-load");
    let (h, p, over) = over_cap_marks("over-cap-load");
    h.server.try_save().unwrap();
    drop(h);
    let back = reopen("w");
    checked_row(&back.server.world, &p);
    drop(back);
    let mut s = saved("w");
    s.plan_marks = Some(over);
    write_saved("w", &s);
    let mut back = reopen("w");
    assert!(back.server.world.plan_tables.marks.is_empty(), "the over-cap mark table is dropped");
    assert!(back.server.world.plan_tables.makers.is_empty(), "and the maker table with it");
    let q = capture(&mut back.server.world, 10, block::STONE, &root("over-cap-load-2"), Owner::Persona(persona()));
    checked_row(&back.server.world, &q);
}

// ── Saving ──────────────────────────────────────────────────────────

/// Decision 15 — a sleeping world saves both fields back exactly as it loaded them, even rows a keeping world
/// would write in another order (here a repeated, out-of-order key and an unsorted design table).
#[test]
fn an_asleep_world_saves_the_tables_back_byte_for_byte() {
    let _g = WorldsRootGuard::new("plan-tables-asleep");
    let mut h = fresh("w");
    h.server.try_save().unwrap();
    let row = |b: u8| MarkRow { design_hash: [b; 32], sig: [b; 64], ancestors: vec![None] };
    let marks = vec![(MarkKey([9; 32]), row(9)), (MarkKey([2; 32]), row(2)), (MarkKey([9; 32]), row(7))];
    let maker = |d: Drew| MakerRow { drew: Some(d), holds: BTreeMap::new() };
    let makers = vec![([8u8; 32], maker(Drew::Anonymous)), ([1u8; 32], maker(Drew::Key(AuthorKey::Npub("npub1x".into()))))];
    let mut s = saved("w");
    s.plan_makers = table(&makers);
    s.plan_marks = table(&marks);
    write_saved("w", &s);
    let asleep = open_as("w", KeepRole::Asleep);
    asleep.server.try_save().unwrap();
    let back = saved("w");
    assert_eq!(back.plan_makers, s.plan_makers, "the maker table, byte for byte");
    assert_eq!(back.plan_marks, s.plan_marks, "the mark table, byte for byte");
    // The same save opened awake is written in its canonical form (so the bytes above were not canonical).
    let awake = open_as("w", KeepRole::Keeps);
    assert_eq!(awake.server.world.plan_tables.marks[&MarkKey([9; 32])], row(7), "the later row wins");
    awake.server.try_save().unwrap();
    let canon = saved("w");
    assert_ne!(canon.plan_makers, s.plan_makers);
    assert_ne!(canon.plan_marks, s.plan_marks);
}

/// Decision 15 — the live digest covers both tables: it changes when only a maker row or only a mark row
/// changes.
#[test]
fn the_live_digest_covers_both_plan_tables() {
    let _g = WorldsRootGuard::new("plan-tables-digest");
    let mut s = crate::server::GameServer::new(0, "digest".into(), 42);
    let base = s.sim_digest();
    assert_eq!(base, s.sim_digest());
    s.world.plan_tables.makers.insert([3; 32], MakerRow { drew: Some(Drew::Anonymous), holds: BTreeMap::new() });
    let with_maker = s.sim_digest();
    assert_ne!(base, with_maker, "only a maker row changed");
    s.world.plan_tables.makers.get_mut(&[3; 32]).unwrap().holds.insert(MarkKey([4; 32]), AuthorKey::Npub("npub1y".into()));
    assert_ne!(with_maker, s.sim_digest(), "only a claim changed");
    s.world.plan_tables.makers.clear();
    assert_eq!(base, s.sim_digest());
    s.world.plan_tables.marks.insert(MarkKey([5; 32]), MarkRow { design_hash: [5; 32], sig: [5; 64], ancestors: Vec::new() });
    assert_ne!(base, s.sim_digest(), "only a mark row changed");
}

// ── Leaving the machine ─────────────────────────────────────────────

/// A world with a signed-in and a signed-out capture, saved: its `WorldSave`.
fn captured_world(name: &str, dir: &std::path::Path) -> (crate::save::WorldSave, PlanData, PlanData) {
    let mut h = fresh(name);
    let a = capture(&mut h.server.world, 0, block::STONE, dir, Owner::Persona(persona()));
    let b = capture(&mut h.server.world, 10, block::OAK_PLANKS, dir, Owner::SignedOut);
    h.server.try_save().unwrap();
    (saved(name), a, b)
}

/// Decision 2, R1 — a world export drops every maker row and keeps the marks.
#[test]
fn an_exported_world_has_no_maker_rows_and_keeps_marks() {
    let _g = WorldsRootGuard::new("plan-tables-export");
    let dir = root("export");
    let (save, a, b) = captured_world("w", &dir);
    assert_eq!(makers_in(&save.plan_makers).len(), 2);
    let bytes = crate::world_archive::pack_world_for_export(&WorldMeta::new("w"), saved("w"), &World::new(), &[]).unwrap();
    let (_, shared, _) = crate::world_archive::unpack_world(&bytes, &mut World::new()).unwrap();
    assert_eq!(shared.plan_makers, None, "no maker row leaves the machine");
    assert_eq!(marks_in(&shared.plan_marks), marks_in(&save.plan_marks), "every mark goes with the world");
    assert!(marks_in(&shared.plan_marks).contains_key(&a.mark.unwrap()));
    assert!(marks_in(&shared.plan_marks).contains_key(&b.mark.unwrap()));
}

/// Decision 2, R1 — a world arriving from outside brings no maker row, even from a hand-made archive that
/// carries one; its marks come in.
#[test]
fn an_imported_world_brings_no_maker_rows() {
    let _g = WorldsRootGuard::new("plan-tables-import");
    let dir = root("import");
    let (save, _, _) = captured_world("w", &dir);
    let own = crate::world_archive::pack_world(&WorldMeta::new("w"), &save, &World::new(), &[]).unwrap();
    let (_, kept, _) = crate::world_archive::unpack_world(&own, &mut World::new()).unwrap();
    assert_eq!(kept.plan_makers, save.plan_makers, "the owner's own archive keeps its rows");
    let (_, incoming, _) = crate::world_archive::unpack_world_for_import(&own, &mut World::new()).unwrap();
    assert_eq!(incoming.plan_makers, None, "an import clears them");
    assert_eq!(marks_in(&incoming.plan_marks), marks_in(&save.plan_marks));
}

/// Decision 3 — an export checks every mark against the design hash its row holds: a hand-edited row whose
/// mark fails goes, a good one stays, and a failing ancestor becomes `None` in its place.
#[test]
fn an_export_drops_a_hand_edited_bad_mark_and_keeps_a_good_one() {
    let _g = WorldsRootGuard::new("plan-tables-bad-mark");
    let dir = root("bad-mark");
    let mut h = fresh("w");
    let good = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::SignedOut);
    let bad = capture(&mut h.server.world, 10, block::OAK_PLANKS, &dir, Owner::SignedOut);
    let mut c = lay(&mut h.server.world, 20, 3, block::STONE);
    c.mark_as_derivative = true;
    let child = commit(&mut h.server.world, &mut crate::inventory::Inventory::new(), c, Some(&good), &dir, Owner::SignedOut).committed_plan;
    let t = &mut h.server.world.plan_tables;
    t.marks.get_mut(&bad.mark.unwrap()).unwrap().sig[0] ^= 1;
    let row = t.marks.get_mut(&child.mark.unwrap()).unwrap();
    let ancestor = row.ancestors[0].as_mut().unwrap();
    ancestor.0[0] ^= 1; // the ancestor's design hash, hand-edited: its mark no longer checks out
    h.server.try_save().unwrap();
    let bytes = crate::world_archive::pack_world_for_export(&WorldMeta::new("w"), saved("w"), &World::new(), &[]).unwrap();
    let (_, shared, _) = crate::world_archive::unpack_world(&bytes, &mut World::new()).unwrap();
    let marks = marks_in(&shared.plan_marks);
    assert!(!marks.contains_key(&bad.mark.unwrap()), "the bad mark is dropped");
    assert_eq!(marks.get(&good.mark.unwrap()), h.server.world.plan_tables.marks.get(&good.mark.unwrap()), "the good one is kept");
    assert_eq!(marks[&child.mark.unwrap()].ancestors, vec![None], "a bad ancestor is dropped in its place");
}

/// T7 — a handover's copy: a persona key stays as it is; a seat key is never mapped to the source's npub (a
/// seat proves nobody): the seat-0 and seat-1 `drew` become anonymous, a seat's claim goes, a persona's claim
/// stays; the checkpoint then finds no seat, and refuses a copy that still names one.
#[test]
fn handover_maps_seat_0_and_drops_unproven_seats() {
    let _g = WorldsRootGuard::new("plan-tables-handover");
    let dir = root("handover");
    let pk = persona();
    let mut h = fresh("w");
    let a = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    h.server.try_save().unwrap();
    let mut save = saved("w");
    let mut makers = makers_in(&save.plan_makers);
    let seat = |n: u8| MakerRow { drew: Some(Drew::Key(AuthorKey::Local(n))), holds: BTreeMap::new() };
    makers.insert([0xB0; 32], seat(0));
    let mut c = seat(1);
    c.holds.insert(MarkKey([1; 32]), AuthorKey::Local(1));
    c.holds.insert(MarkKey([2; 32]), AuthorKey::Npub("npub1friend".into()));
    makers.insert([0xC1; 32], c);
    let mut d = MakerRow::default();
    d.holds.insert(MarkKey([3; 32]), AuthorKey::Local(0));
    makers.insert([0xD0; 32], d);
    save.plan_makers = table(&makers);
    assert!(plan_tables::names_a_seat(&save.plan_makers));
    write_saved("w", &save);
    let mut copy = saved("w");
    crate::handover::live::eligibility::neutralise(&mut copy, "npub1source").expect("the copy is made");
    let out = makers_in(&copy.plan_makers);
    assert_eq!(out[&design_hash(&a)].drew, Some(Drew::Key(npub_of(&pk))), "a persona key stays as it is");
    assert_eq!(out[&[0xB0; 32]].drew, Some(Drew::Anonymous), "seat 0 is never mapped to the source");
    assert_eq!(out[&[0xC1; 32]].drew, Some(Drew::Anonymous));
    assert_eq!(
        out[&[0xC1; 32]].holds,
        BTreeMap::from([(MarkKey([2; 32]), AuthorKey::Npub("npub1friend".into()))]),
        "a seat's claim goes, a persona's stays"
    );
    assert!(!out.contains_key(&[0xD0; 32]), "a row left with nothing goes");
    assert!(!plan_tables::names_a_seat(&copy.plan_makers));
    assert!(out.values().all(|r| r.drew != Some(Drew::Key(AuthorKey::Npub("npub1source".into())))));
    assert_eq!(copy.plan_marks, save.plan_marks, "the marks name nobody and cross as they are");
    // The receiver's neutral-copy check, on an otherwise neutral copy: passes with the neutralised table,
    // refuses the table that still names a seat.
    let check = |makers: &Option<SavedTable>| {
        let mut neutral = crate::save::minimal_world_save_for_tests(1);
        neutral.player_y = 0.0; // a neutral copy places no player
        neutral.plan_makers = makers.clone();
        crate::handover::checkpoint::validate_neutral_for_tests(&neutral)
    };
    assert_eq!(check(&copy.plan_makers), Ok(()));
    assert_eq!(check(&save.plan_makers), Err("Invalid(\"seat-numbered ownership\")".to_string()), "a copy still naming a seat is refused");
}

/// T7 — a signed-out capture by seat 0 stays anonymous after a handover, whoever hands the world over.
#[test]
fn a_signed_out_capture_stays_anonymous_after_handover() {
    let _g = WorldsRootGuard::new("plan-tables-anon-handover");
    let dir = root("anon-handover");
    let mut h = fresh("w");
    let p = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::SignedOut);
    h.server.try_save().unwrap();
    let mut copy = saved("w");
    crate::handover::live::eligibility::neutralise(&mut copy, "npub1someoneelse").expect("the copy is made");
    assert_eq!(makers_in(&copy.plan_makers)[&design_hash(&p)].drew, Some(Drew::Anonymous));
}

/// The bag a capture lands in is the seat's own: a full bag captures nothing and marks nothing.
#[test]
fn a_capture_into_a_full_bag_makes_no_mark() {
    let dir = root("full-bag");
    let mut w = World::new();
    let mut inv = crate::inventory::Inventory::new();
    while inv.add_item(ItemStack { item: Item::Block(block::DIRT), count: 64 }).is_none() {}
    let mut pending = lay(&mut w, 0, 2, block::STONE);
    let r = plan_tables::commit_capture(&mut w, &mut inv, &mut pending, None, true, &dir, Owner::Persona(persona()));
    assert!(!r.plan_inserted);
    assert!(r.tile_positions.is_empty());
    for &pos in &pending.candidate.tile_positions {
        assert!(matches!(
            w.face_attachment_at(pos, crate::mesh::Face::Top.index()),
            Some(FaceAttachment::BlueprintBlank)
        ));
    }
    assert_eq!(r.committed_plan.mark, None);
    assert!(w.plan_tables.marks.is_empty() && w.plan_tables.makers.is_empty());
    assert_eq!(files_under(&dir), 0);
}

/// The two real capture sites in `game_loop.rs` (no frame drives them in a fast test): the Capture dialog's
/// confirm commits through `plan_tables::commit_capture` (its one plain `commit_capture_with_paper` call is
/// the web build's), and the art capture marks before it reads the body and records once the Plan is held.
#[test]
fn both_capture_sites_mark_and_record() {
    let src = include_str!("../game_loop.rs");
    let confirm = &src[src.find("pub(crate) fn confirm_capture(").expect("confirm_capture")..];
    let confirm = &confirm[..confirm.find("\n    }\n").expect("its end")];
    assert!(confirm.contains("crate::plan_tables::commit_capture("), "confirm_capture commits through the tables");
    let plain = confirm.matches("crate::plan::commit_capture_with_paper(").count();
    assert_eq!(plain, 1, "one plain commit");
    let at = confirm.find("crate::plan::commit_capture_with_paper(").unwrap();
    assert!(confirm[..at].trim_end().ends_with("#[cfg(target_arch = \"wasm32\")]\n        let result =") || confirm[..at].ends_with("#[cfg(target_arch = \"wasm32\")]\n        let result = "), "and it is the web build's");
    let art = &src[src.find("crate::plan::capture_art(").expect("the art capture")..];
    let art = &art[..art.find("capture_art refused").expect("its end")];
    let prepare = art.find("crate::plan_tables::prepare_capture(").expect("the art capture is marked");
    assert!(prepare < art.find("plan_to_wire(&candidate.data)").unwrap(), "before its body is read");
    let add = art.find(".add_item(plan_stack).is_none()").expect("the bag insert");
    assert!(art[add..].contains("self.world.plan_tables.record(prepared)"), "and recorded once it is held");
}

/// S11b G1, S11-11 (T9) — a saved table is decoded under the cap as its limit (bincode's options-based reader,
/// since its slice decode ignores a configured limit): an encoding past the cap is refused, and one within it
/// decodes to what was saved, byte for byte the layout `bincode::serialize` writes.
#[test]
fn a_saved_table_past_the_cap_is_refused_by_the_limited_decode() {
    use crate::plan_tables::decode_table;
    let mut rows = makers_past(MAX_TABLE_BYTES, Drew::Anonymous);
    let past = bincode::serialize(&rows).unwrap();
    assert!(past.len() as u64 > MAX_TABLE_BYTES);
    assert!(decode_table::<BTreeMap<[u8; 32], MakerRow>>(&past).is_err(), "past the cap: refused");
    let last = *rows.keys().next_back().unwrap();
    rows.remove(&last);
    let within = bincode::serialize(&rows).unwrap();
    assert!(within.len() as u64 <= MAX_TABLE_BYTES);
    assert_eq!(decode_table::<BTreeMap<[u8; 32], MakerRow>>(&within).expect("within the cap"), rows, "round trip");
}
