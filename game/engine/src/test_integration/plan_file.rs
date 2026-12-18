//! Tier 3 S11 step H3a — the `.axeplan` file and the one admission path, through the real route: a capture
//! committed as `confirm_capture` commits it, written with `plan_file::encode`, read back with
//! `plan_file::decode` / `plan_file::open`, admitted and recorded in a second world (decision 6; T3, T4, T5).

use super::plan_tables::{checked_row, commit, files_under, lay, persona, root};
use crate::block;
use crate::item::{Item, ItemStack};
use crate::persona_store::Owner;
use crate::plan::{content_hash, PlanData};
use crate::plan_file::{self, link_hash, unpaired_link_hash, FileRefusal, Incoming, MAX_FILE_BYTES};
use crate::plan_mark::{self, Mark};
use crate::plan_wash::{design_hash, name_of};
use crate::world::World;

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// A capture of `n` stone tiles at `x0` under the typed name `name`, by `owner`, its mark's row in `w`.
fn named_capture(w: &mut World, x0: i32, n: i32, name: &str, dir: &std::path::Path, owner: Owner) -> PlanData {
    let mut pending = lay(w, x0, n, block::STONE);
    pending.candidate.data.name = name.to_string();
    commit(w, &mut crate::inventory::Inventory::new(), pending, None, dir, owner).committed_plan
}

/// The file's payload as written, with no blanking on the way (what is really in the bytes).
fn raw(bytes: &[u8]) -> Incoming {
    assert_eq!(&bytes[..5], b"AXPL\x01", "magic and version");
    bincode::deserialize(&bytes[5..]).expect("the payload")
}

/// A file read and admitted, then recorded in `w` as H3b's action records a Plan once it is held.
fn arrive(w: &mut World, bytes: &[u8]) -> PlanData {
    let admitted = plan_file::admit(plan_file::decode(bytes).expect("decodes")).expect("admitted");
    plan_file::record(w, admitted)
}

fn no_text(p: &PlanData) {
    assert_eq!((p.name.as_str(), p.author_npub.as_str(), p.authored_in.as_str()), ("", "", ""));
    for l in &p.derivation_chain {
        assert_eq!((l.plan_name.as_str(), l.author_npub.as_str(), l.captured_at), ("", "", 0));
    }
}

/// Decision 6, T3 — the file holds no text and no title hash; a file hand-edited to carry text in every text
/// field and the content hash of a private title is blanked again when it is read, and its chain is rebuilt
/// when it is admitted, so nothing of the title survives anywhere, and writing it out again blanks again.
#[test]
fn the_plan_file_has_no_text_and_rereading_blanks_again() {
    let dir = root("file-no-text");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Moonlit Barn", &dir, Owner::SignedOut);
    let title_hash = plan.derivation_chain.last().unwrap().plan_hash;
    assert_eq!(title_hash, content_hash(&PlanData { derivation_chain: Vec::new(), ..plan.clone() }), "a title hash");
    let bytes = plan_file::encode(&plan, &a.plan_tables).unwrap();
    for word in ["Moonlit Barn", "survival", "creative"] {
        assert!(!contains(&bytes, word.as_bytes()), "{word:?} is not in the file");
    }
    assert!(!contains(&bytes, &title_hash), "the title hash is not in the file");
    let written = raw(&bytes);
    no_text(&written.plan);
    assert!(!written.plan.is_master);
    assert_eq!(written.plan.derivation_chain[0].plan_hash, link_hash(&design_hash(&plan)), "R-H3a-1: its own design");

    // Hand-edited: text everywhere, the title hash back on the link.
    let mut edited = written.clone();
    edited.plan.name = "Secret Message".into();
    edited.plan.author_npub = "npub1secret".into();
    edited.plan.authored_in = "Secret Place".into();
    for l in &mut edited.plan.derivation_chain {
        l.plan_name = "Secret Message".into();
        l.author_npub = "npub1secret".into();
        l.captured_at = 99;
        l.plan_hash = title_hash;
    }
    let edited = plan_file::encode_incoming(&edited).unwrap();
    assert!(contains(&edited, b"Secret Message"), "the edit is in the bytes");
    let reread = plan_file::decode(&edited).unwrap();
    no_text(&reread.plan);

    let mut b = World::new();
    let held = arrive(&mut b, &edited);
    let shown = format!("{held:?}");
    assert!(!shown.contains("Secret") && !shown.contains("npub1secret"), "no text survives: {shown}");
    assert!(held.derivation_chain.iter().all(|l| l.plan_hash != title_hash), "no title hash survives admission");
    assert_eq!(held.mark, plan.mark, "the mark crossed");
    let again = plan_file::encode(&held, &b.plan_tables).unwrap();
    no_text(&raw(&again).plan);
    assert!(!contains(&again, name_of(&design_hash(&plan)).as_bytes()), "the generated name is never written");
}

/// B §9 — a name typed into a file by hand is gone once the file is read.
#[test]
fn a_hand_edited_name_in_a_plan_file_is_blanked_on_read() {
    let mut p = crate::plan::PlanData::from_imported(String::new(), 1, 1, 1, vec![crate::plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }]);
    p.name = "Meet me at the mill".into();
    let bytes = plan_file::encode_incoming(&Incoming { plan: p, mark: None, ancestors: Vec::new() }).unwrap();
    assert!(contains(&bytes, b"Meet me at the mill"));
    assert_eq!(plan_file::decode(&bytes).unwrap().plan.name, "");
    let admitted = plan_file::admit(plan_file::decode(&bytes).unwrap()).unwrap();
    assert_eq!(admitted.plan.name, name_of(&design_hash(&admitted.plan)));
}

/// Decision 6, T5 — a small malformed file (cut short, a trailing byte, the wrong magic, a length past the
/// file, a body that is not sound) is refused, and nothing is stored: no mark row, no body in the store. The
/// good file it was made from is taken, as a control.
#[test]
fn a_small_malformed_file_is_refused_and_nothing_is_stored() {
    let _worlds = crate::save::WorldsRootGuard::new("plan-file-malformed");
    let dir = root("file-malformed");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Hut", &dir, Owner::SignedOut);
    let good = plan_file::encode(&plan, &a.plan_tables).unwrap();
    let mut unsound = raw(&good);
    unsound.plan.cells[0].rx = 40;
    let mut trailing = good.clone();
    trailing.push(7);
    let mut magic = good.clone();
    magic[..4].copy_from_slice(b"AXPM");
    let mut length = good.clone();
    length[6..14].copy_from_slice(&(1u64 << 40).to_le_bytes());
    let bad: Vec<(&str, Vec<u8>, FileRefusal)> = vec![
        ("cut short", good[..good.len() / 2].to_vec(), FileRefusal::Malformed),
        ("a trailing byte", trailing, FileRefusal::Malformed),
        ("the wrong magic", magic, FileRefusal::Malformed),
        ("a length past the file", length, FileRefusal::Malformed),
        ("not sound", plan_file::encode_incoming(&unsound).unwrap(), FileRefusal::Unsound),
    ];
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let store = crate::plan_store::root_for_test();
    let mut b = World::new();
    for (what, bytes, why) in bad {
        let path = files.join("bad.axeplan");
        std::fs::write(&path, &bytes).unwrap();
        let got = plan_file::open(&path).map(|admitted| plan_file::record(&mut b, admitted));
        assert_eq!(got.err(), Some(why), "{what}");
        assert!(b.plan_tables.marks.is_empty() && b.plan_tables.makers.is_empty(), "{what}: no row");
        assert_eq!(files_under(&store), 0, "{what}: nothing in the store");
    }
    let path = files.join("good.axeplan");
    std::fs::write(&path, &good).unwrap();
    let held = plan_file::record(&mut b, plan_file::open(&path).expect("the good file opens"));
    assert_eq!(b.plan_tables.marks.len(), 1, "the control's mark row");
    assert!(b.plan_tables.makers.is_empty(), "a Plan that only arrived has no drawer here");
    assert_eq!(files_under(&store), 1, "the control's body is remembered");
    assert_eq!(crate::plan_store::resolve(crate::plan::marker(&held)), Some(held));
}

/// Decision 10 — a copy renamed in this world, written to a file, carries neither its new name nor the name
/// its link was captured under; drawn into another world, named again and written again, still none.
#[test]
fn a_renamed_local_copy_exported_again_carries_no_name() {
    let dir = root("file-renamed");
    let mut a = World::new();
    let mut plan = named_capture(&mut a, 0, 2, "Stone Row", &dir, Owner::SignedOut);
    assert!(crate::plan_claim::name_copy(&mut plan, "Secret Barn"));
    assert_eq!(plan.derivation_chain[0].plan_name, "Stone Row", "the link keeps the capture's name in this world");
    let bytes = plan_file::encode(&plan, &a.plan_tables).unwrap();
    assert!(!contains(&bytes, b"Stone Row") && !contains(&bytes, b"Secret Barn"));
    let mut b = World::new();
    let mut held = arrive(&mut b, &bytes);
    assert!(crate::plan_claim::name_copy(&mut held, "Second Name"));
    let again = plan_file::encode(&held, &b.plan_tables).unwrap();
    assert!(!contains(&again, b"Second Name") && !contains(&again, b"Stone Row") && !contains(&again, b"Secret Barn"));
    assert_eq!(raw(&again).mark, raw(&bytes).mark, "the mark travels on");
    assert!(raw(&again).mark.is_some());
}

/// Decision 6, T3 — one Plan under two private titles (the name, the link's name, and the link's title hash
/// all differ) writes one file, byte for byte; so do two unmarked Plans of one design.
#[test]
fn two_files_with_different_private_titles_are_byte_identical() {
    let dir = root("file-titles");
    let mut w = World::new();
    let alpha = named_capture(&mut w, 0, 2, "Alpha", &dir, Owner::SignedOut);
    let mut beta = alpha.clone();
    beta.name = "Beta".into();
    beta.derivation_chain[0].plan_name = "Beta".into();
    beta.derivation_chain[0].plan_hash = content_hash(&PlanData { derivation_chain: Vec::new(), ..beta.clone() });
    assert_ne!(beta.derivation_chain[0].plan_hash, alpha.derivation_chain[0].plan_hash, "two title hashes");
    let (fa, fb) = (plan_file::encode(&alpha, &w.plan_tables).unwrap(), plan_file::encode(&beta, &w.plan_tables).unwrap());
    assert_eq!(fa, fb);
    assert!(raw(&fa).mark.is_some(), "and marked");

    let cells = alpha.cells.clone();
    let (x, y) = (
        PlanData::from_imported("One".into(), alpha.width, alpha.depth, alpha.height, cells.clone()),
        PlanData::from_imported("Two".into(), alpha.width, alpha.depth, alpha.height, cells),
    );
    assert_ne!(x.derivation_chain[0].plan_hash, y.derivation_chain[0].plan_hash);
    assert_eq!(plan_file::encode(&x, &w.plan_tables).unwrap(), plan_file::encode(&y, &w.plan_tables).unwrap());
}

/// A signed-in persona's marked capture, its file, the persona's key and the mark's secret.
fn marked_file(tag: &str, name: &str) -> (PlanData, Vec<u8>, [u8; 32], [u8; 32]) {
    let dir = root(tag);
    let pk = persona();
    let mut w = World::new();
    let plan = named_capture(&mut w, 0, 3, name, &dir, Owner::Persona(pk));
    let key = plan.mark.expect("marked");
    let secrets = plan_mark::MarkSecrets::load(&plan_mark::secrets_path(&dir, &pk));
    let secret = secrets.secret_for(&key).expect("the persona keeps the secret").bytes();
    let bytes = plan_file::encode(&plan, &w.plan_tables).unwrap();
    assert_eq!(raw(&bytes).mark, Some(checked_row(&w, &plan).mark(key)), "the world's mark for it");
    (plan, bytes, pk, secret)
}

fn no_name_or_key(bytes: &[u8], name: &str, pk: &[u8; 32], secret: &[u8; 32]) {
    let npub = crate::hosted_server::verified_npub(Some(*pk)).unwrap();
    assert!(!contains(bytes, name.as_bytes()), "no name");
    assert!(!contains(bytes, pk), "no persona key");
    assert!(!contains(bytes, hex::encode(pk).as_bytes()), "no persona key in hex");
    assert!(!contains(bytes, npub.as_bytes()), "no npub");
    assert!(!contains(bytes, secret), "no secret");
    assert!(!contains(bytes, hex::encode(secret).as_bytes()), "no secret in hex");
}

/// Decisions 4, 6 — a signed-in persona's marked Plan writes its mark (key and signature, checking out in a
/// world that never saw it) and neither its name nor any key of the persona's.
#[test]
fn a_marked_plan_exports_its_mark_with_no_name_or_key() {
    let (plan, bytes, pk, secret) = marked_file("file-marked", "Q7Z-marker-name");
    let mark = raw(&bytes).mark.unwrap();
    assert!(contains(&bytes, &mark.key.0) && contains(&bytes, &mark.sig));
    no_name_or_key(&bytes, "Q7Z-marker-name", &pk, &secret);
    let mut b = World::new();
    let held = arrive(&mut b, &bytes);
    assert_eq!(held.mark, plan.mark);
    assert!(plan_mark::verify_mark(&b.plan_tables.marks[&mark.key].mark(mark.key), &design_hash(&held)));
}

/// B §9 — written with a marker string for a name: the file holds the blocks and the mark, and no name or key.
#[test]
fn a_plan_file_carries_blocks_and_a_mark_and_no_name_or_key() {
    let (plan, bytes, pk, secret) = marked_file("file-blocks", "ZZ-MARKER-STRING-ZZ");
    let written = raw(&bytes);
    assert_eq!((written.plan.width, written.plan.depth, written.plan.height), (plan.width, plan.depth, plan.height));
    assert_eq!(written.plan.cells, plan.cells, "the blocks");
    assert_eq!(written.mark.map(|m| m.key), plan.mark, "the mark");
    no_name_or_key(&bytes, "ZZ-MARKER-STRING-ZZ", &pk, &secret);
}

/// B §3.5, §9 — a Plan from outside shows the two words of its design hash, and is no Master.
#[test]
fn a_plan_from_outside_shows_a_generated_name() {
    let dir = root("file-generated");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Granny's Shed", &dir, Owner::SignedOut);
    let mut b = World::new();
    let held = arrive(&mut b, &plan_file::encode(&plan, &a.plan_tables).unwrap());
    assert_eq!(held.name, name_of(&design_hash(&plan)));
    assert!(!held.name.is_empty() && !held.is_master);
    assert!(held.derivation_chain.iter().all(|l| l.plan_name == name_of(&l.plan_hash)));
}

/// T3, T4 — two designs that arrive by file with the same (blank) title keep their own build counts.
#[test]
fn two_file_designs_keep_separate_build_counts() {
    let dir = root("file-counts");
    let mut a = World::new();
    let one = named_capture(&mut a, 0, 2, "Same", &dir, Owner::SignedOut);
    let two = named_capture(&mut a, 10, 3, "Same", &dir, Owner::SignedOut);
    let mut b = World::new();
    let one = arrive(&mut b, &plan_file::encode(&one, &a.plan_tables).unwrap());
    let two = arrive(&mut b, &plan_file::encode(&two, &a.plan_tables).unwrap());
    let (k1, k2) = (crate::plan_builds::build_key(&one), crate::plan_builds::build_key(&two));
    assert_ne!(k1, k2, "two designs, two keys");
    for p in [&one, &one, &two] {
        // What `plan::complete_build` notes for a finished build.
        b.plan_builds.note_completed(crate::plan_builds::build_key(p), &crate::plan_builds::ancestors_of(p));
    }
    assert_eq!((b.plan_builds.counts(&k1).built, b.plan_builds.counts(&k2).built), (2, 1));
}

/// Decision 3, T3 — a derivative's file carries its parent's (design hash, mark): in a world that never saw
/// the parent, the parent's mark checks out against the carried design hash although the child's cells are
/// not the parent's, the chain names the parent by its design, and a Save As there carries both on.
#[test]
fn a_parent_mark_verifies_with_different_cells_in_a_world_that_never_saw_the_parent() {
    let dir = root("file-parent");
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "Parent", &dir, Owner::SignedOut);
    let parent_mark = checked_row(&a, &parent).mark(parent.mark.unwrap());
    let mut pending = lay(&mut a, 10, 3, block::OAK_PLANKS);
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut crate::inventory::Inventory::new(), pending, Some(&parent), &dir, Owner::SignedOut).committed_plan;
    assert_ne!(child.cells, parent.cells);

    let mut b = World::new();
    let held = arrive(&mut b, &plan_file::encode(&child, &a.plan_tables).unwrap());
    let row = checked_row(&b, &held);
    assert_eq!(row.ancestors, vec![Some((design_hash(&parent), parent_mark))]);
    assert!(plan_mark::verify_mark(&parent_mark, &design_hash(&parent)));
    assert!(!b.plan_tables.marks.contains_key(&parent_mark.key), "b never saw the parent");
    assert_eq!(held.derivation_chain[0].plan_hash, link_hash(&design_hash(&parent)), "the parent by its design");
    assert_eq!(held.derivation_chain[1].plan_hash, link_hash(&design_hash(&held)), "R-H3a-1: its own design");

    let child_mark = row.mark(held.mark.unwrap());
    let mut inv = crate::inventory::Inventory::new();
    assert!(inv.add_item(ItemStack { item: Item::Plan(Box::new(held.clone())), count: 1 }).is_none());
    let mut pending = lay(&mut b, 20, 4, block::GLASS);
    pending.mark_as_derivative = true;
    let grandchild = commit(&mut b, &mut inv, pending, Some(&held), &dir, Owner::SignedOut).committed_plan;
    assert_eq!(
        checked_row(&b, &grandchild).ancestors,
        vec![Some((design_hash(&parent), parent_mark)), Some((design_hash(&held), child_mark))]
    );
}

/// Ruling R-H3a-1 — a parent and its derivative, both admitted by file into one world that never saw either
/// captured, meet: the parent's own link and the child's link to it are one hash (`link_hash` of the parent's
/// design), so a build of the child counts towards the parent's own "built from" there. A link with no carried
/// pair (the derivative of an unmarked parent) still takes the child's design and its index.
#[test]
fn a_parent_and_a_derivative_admitted_into_one_world_share_the_parents_link_hash() {
    let dir = root("file-meet");
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "Parent", &dir, Owner::SignedOut);
    let mut pending = lay(&mut a, 10, 3, block::OAK_PLANKS);
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut crate::inventory::Inventory::new(), pending, Some(&parent), &dir, Owner::SignedOut).committed_plan;

    let mut b = World::new();
    let parent_held = arrive(&mut b, &plan_file::encode(&parent, &a.plan_tables).unwrap());
    let child_held = arrive(&mut b, &plan_file::encode(&child, &a.plan_tables).unwrap());
    let parent_key = crate::plan_builds::build_key(&parent_held);
    assert_eq!(parent_key, link_hash(&design_hash(&parent)), "the parent's own link is its design's");
    assert_eq!(child_held.derivation_chain[0].plan_hash, parent_key, "the child names the parent by the same hash");
    assert_eq!(crate::plan_builds::ancestors_of(&child_held), vec![parent_key]);
    assert_ne!(crate::plan_builds::build_key(&child_held), parent_key, "the child keeps its own key");
    b.plan_builds.note_completed(crate::plan_builds::build_key(&child_held), &crate::plan_builds::ancestors_of(&child_held));
    assert_eq!(b.plan_builds.counts(&parent_key).built_from, 1, "the child's build reaches the parent's count");

    // An unmarked parent carries no pair: the child's link to it is the child-and-index form.
    let mut unmarked = child.clone();
    unmarked.mark = None;
    let mut c = World::new();
    let held = arrive(&mut c, &plan_file::encode(&unmarked, &a.plan_tables).unwrap());
    assert_eq!(held.derivation_chain[0].plan_hash, unpaired_link_hash(&design_hash(&held), 0));
}

/// B §3.3, §9 — a mark that does not check out is dropped, never refused on: the Plan arrives unmarked with
/// no row; an ancestor that fails becomes `None` and the Plan's own good mark stays; a mark signed for another
/// design, and one on a version-1 body, are dropped too.
#[test]
fn a_bad_mark_is_dropped_not_refused() {
    let dir = root("file-bad-mark");
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "P", &dir, Owner::SignedOut);
    let mut pending = lay(&mut a, 10, 3, block::STONE);
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut crate::inventory::Inventory::new(), pending, Some(&parent), &dir, Owner::SignedOut).committed_plan;
    let good = raw(&plan_file::encode(&child, &a.plan_tables).unwrap());

    // The Plan's own mark broken.
    let mut broken = good.clone();
    broken.mark.as_mut().unwrap().sig[0] ^= 1;
    let admitted = plan_file::admit(broken).expect("not refused");
    assert_eq!((admitted.mark, admitted.plan.mark), (None, None));
    assert_eq!(admitted.plan.cells, child.cells);
    let mut b = World::new();
    let held = plan_file::record(&mut b, admitted);
    assert_eq!(held.mark, None);
    assert!(b.plan_tables.marks.is_empty(), "no row for a dropped mark");

    // An ancestor broken: it alone goes.
    let mut ancestor = good.clone();
    if let Some((_, m)) = ancestor.ancestors[0].as_mut() {
        m.sig[5] ^= 1;
    }
    let admitted = plan_file::admit(ancestor).unwrap();
    assert_eq!(admitted.ancestors, vec![None]);
    assert_eq!(admitted.mark, good.mark, "the Plan's own mark stays");

    // A good signature, but for another design.
    let secret = plan_mark::fresh_secret().unwrap();
    let foreign: Mark = plan_mark::sign_mark(&secret, &design_hash(&parent)).unwrap();
    let admitted = plan_file::admit(Incoming { mark: Some(foreign), ..good.clone() }).unwrap();
    assert_eq!(admitted.mark, None);

    // A version-1 body signed over its own (version-1) design: a version-1 Plan carries no mark.
    let mut old = good.plan.clone();
    old.version = 1;
    old.mark = None;
    let signed = plan_mark::sign_mark(&secret, &design_hash(&old)).unwrap();
    let admitted = plan_file::admit(Incoming { plan: old, mark: Some(signed), ancestors: Vec::new() }).unwrap();
    assert_eq!((admitted.mark, admitted.plan.mark, admitted.plan.version), (None, None, 1));
}

/// T9 — an arriving Plan's mark row is written only within the table cap; past it the Plan arrives unmarked.
/// A world that does not keep the tables writes no row.
#[test]
fn an_arriving_mark_past_the_table_cap_or_in_a_world_that_does_not_keep_is_dropped() {
    let dir = root("file-cap");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "P", &dir, Owner::SignedOut);
    let bytes = plan_file::encode(&plan, &a.plan_tables).unwrap();
    let mut joined = World::new();
    joined.plan_keep.set_role(crate::plan_keep::KeepRole::Off);
    assert_eq!(arrive(&mut joined, &bytes).mark, None);
    assert!(joined.plan_tables.marks.is_empty());

    // Fill the tables to within one row of the cap (a row of no ancestors is the size of the arriving one).
    let row = |k: [u8; 32]| crate::plan_tables::MarkRow { design_hash: k, sig: [0; 64], ancestors: Vec::new() };
    let per = bincode::serialized_size(&(crate::plan_mark::MarkKey([0; 32]), row([0; 32]))).unwrap();
    let mut full = World::new();
    for i in 0..((crate::plan_tables::MAX_TABLE_BYTES - 16) / per) as u32 {
        let mut k = [0u8; 32];
        k[..4].copy_from_slice(&i.to_le_bytes());
        full.plan_tables.marks.insert(crate::plan_mark::MarkKey(k), row(k));
    }
    assert!(crate::plan_tables::MAX_TABLE_BYTES - full.plan_tables.encoded_bytes() < per, "less than a row left");
    let rows = full.plan_tables.marks.len();
    let held = arrive(&mut full, &bytes);
    assert_eq!((held.mark, full.plan_tables.marks.len()), (None, rows), "held unmarked, no row");
    assert!(full.plan_tables.encoded_bytes() <= crate::plan_tables::MAX_TABLE_BYTES);
}

/// The writer refuses a body that is not sound (a joined client's stand-in) and writes a file atomically.
#[test]
fn a_stand_in_is_not_written_and_a_file_is_written_whole() {
    let dir = root("file-write");
    let w = World::new();
    let stub = PlanData::marker_placeholder([3; 32], true);
    assert_eq!(plan_file::encode(&stub, &w.plan_tables), Err(FileRefusal::Unsound));
    let p = PlanData::from_imported("x".into(), 1, 1, 1, vec![crate::plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }]);
    let bytes = plan_file::encode(&p, &w.plan_tables).unwrap();
    assert!((bytes.len() as u64) < MAX_FILE_BYTES);
    let path = dir.join(format!("one.{}", plan_file::FILE_EXT));
    plan_file::write_file(&path, &bytes).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(files_under(&dir), 1, "no temporary file left");
    let back = plan_file::open(&path).unwrap();
    assert_eq!(back.plan.cells, p.cells);
}
