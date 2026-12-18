//! Tier 3 S11 step H3b-1 — the folio and the Drafting Table's "Draw from your folio" (decisions 8, 9; T3, T4,
//! T5), through the real routes: a capture committed as `confirm_capture` commits it
//! (`plan_tables::commit_capture`), a gift picked up through the client's own pickup pass
//! (`entity::tick_item_pickups`, then `folio::note_pickups` as the game loop calls it), a plaque copy taken with
//! `plan_copy::take_local` (then `folio::note_plaque_copy`, as `take_plaque_copy` calls it), and a draw through
//! `drafting::draw_from_folio` into a second world. Every folio is on a temporary data root; the Plan store is
//! each test's own worlds root.

use super::plan_copy::{paper, paper_held, plaque, plans, quote_of, seat_at, window};
use super::plan_keep::host;
use super::plan_tables::{checked_row, commit, files_under, lay, persona, root};
use crate::block;
use crate::drafting::{self, DrawRefusal};
use crate::folio::{self, FolioEntry};
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::persona_store::Owner;
use crate::plan::{content_hash, marker, PlanData};
use crate::plan_copy::{take_local, Seat};
use crate::plan_file::{link_hash, FileRefusal};
use crate::plan_wash::{design_hash, name_of};
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::save::WorldsRootGuard;
use crate::world::World;
use glam::Vec3;

pub(super) fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// A capture of `n` stone tiles at `x0` named `name`, by `owner`, committed and stored as `confirm_capture`
/// commits and stores it.
pub(super) fn named_capture(w: &mut World, x0: i32, n: i32, name: &str, dir: &std::path::Path, owner: Owner) -> PlanData {
    let mut pending = lay(w, x0, n, block::STONE);
    pending.candidate.data.name = name.to_string();
    let plan = commit(w, &mut Inventory::new_client(), pending, None, dir, owner).committed_plan;
    crate::plan_store::remember(&plan);
    plan
}

/// Seat `s` (index 0, native) draws `entry` in `w` (a world open to Plans from outside, nothing refused).
fn draw(w: &mut World, s: &mut PlayerSlot, mode: PlayMode, entry: &FolioEntry, dir: &std::path::Path, owner: Owner) -> Result<PlanData, DrawRefusal> {
    draw_under(w, s, 0, mode, entry, &crate::plans_from_outside::Outside::open(), dir, owner)
}

/// Local seat `index` (native) draws `entry` in `w` under `outside`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_under(
    w: &mut World,
    s: &mut PlayerSlot,
    index: usize,
    mode: PlayMode,
    entry: &FolioEntry,
    outside: &crate::plans_from_outside::Outside,
    dir: &std::path::Path,
    owner: Owner,
) -> Result<PlanData, DrawRefusal> {
    drafting::draw_from_folio(w, Seat { slot: s, index, mode, web: false }, entry, outside, dir, owner)
}

pub(super) fn seat() -> PlayerSlot {
    PlayerSlot::new(0, Vec3::ZERO, 1.0)
}

pub(super) fn folio_bytes(dir: &std::path::Path, pk: &[u8; 32]) -> Vec<u8> {
    std::fs::read(folio::path(dir, pk)).unwrap_or_default()
}

/// A draw refused with `want`: nothing in the seat's window, the world's mark table or the folio changed.
#[allow(clippy::too_many_arguments)]
fn refused(w: &mut World, s: &mut PlayerSlot, mode: PlayMode, entry: &FolioEntry, dir: &std::path::Path, owner: Owner, pk: &[u8; 32], want: DrawRefusal) {
    let (before, marks, makers, folio) = (window(s), w.plan_tables.marks.clone(), w.plan_tables.makers.clone(), folio_bytes(dir, pk));
    assert_eq!(draw(w, s, mode, entry, dir, owner).map(|_| ()), Err(want));
    assert_eq!(window(s), before, "{want:?}: nothing taken, nothing added");
    assert_eq!((&w.plan_tables.marks, &w.plan_tables.makers), (&marks, &makers), "{want:?}: no row");
    assert_eq!(folio_bytes(dir, pk), folio, "{want:?}: no folio entry");
}

/// Decision 9 — the Drafting Table draws from the folio with no Builder anywhere (the world holds a table and
/// no villager; the rule asks for none), for 1 Blueprint Paper; every failure (signed out, a body not here, an
/// unsound body, a newer Plan version, no room, no paper, a failed store write) debits nothing, adds nothing,
/// records no mark row and adds no folio entry. The drawn Plan went through admission: washed (the generated
/// name, not a Master), its mark checked and recorded in the drawing world, no maker row there; the folio keeps
/// one entry for that design and mark, now pointing at the drawn body.
#[test]
fn the_drafting_table_draws_without_a_builder_and_a_failed_draw_debits_nothing() {
    let _worlds = WorldsRootGuard::new("folio-draw");
    let dir = root("folio-draw");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    // The capture entered its persona's folio.
    let entries = folio::load(&dir, me).entries().to_vec();
    assert_eq!(entries.len(), 1, "the own capture");
    let entry = entries[0].clone();
    assert_eq!(entry, folio::entry_for(&plan, plan.mark, &a.plan_tables));
    assert_eq!((entry.design_hash, entry.mark.map(|m| m.key), entry.marker), (design_hash(&plan), plan.mark, marker(&plan)));
    assert_eq!(entry.mark, Some(checked_row(&a, &plan).mark(plan.mark.unwrap())), "the mark set");
    assert_eq!(entry.name, name_of(&design_hash(&plan)), "the generated name, never the typed one");

    // Another world: a Drafting Table and nobody at it.
    let mut b = World::new();
    b.set_block(0, 70, 0, block::DRAFTING_TABLE);
    let survival = PlayMode::Survival;
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    refused(&mut b, &mut s, survival, &entry, &dir, Owner::SignedOut, &pk, DrawRefusal::NoFolio);
    let mut gone = entry.clone();
    gone.marker = [0xAB; 32];
    refused(&mut b, &mut s, survival, &gone, &dir, me, &pk, DrawRefusal::NotHere);
    let mut bad = plan.clone();
    bad.cells[0].block_id = block::AIR;
    crate::plan_store::remember(&bad);
    let unsound = FolioEntry { design_hash: design_hash(&bad), marker: marker(&bad), ..entry.clone() };
    refused(&mut b, &mut s, survival, &unsound, &dir, me, &pk, DrawRefusal::NotAdmitted(FileRefusal::Unsound));
    let mut newer = plan.clone();
    newer.version = crate::plan::NEWEST_PLAN_VERSION + 1;
    crate::plan_store::remember(&newer);
    let newer = FolioEntry { design_hash: design_hash(&newer), marker: marker(&newer), ..entry.clone() };
    refused(&mut b, &mut s, survival, &newer, &dir, me, &pk, DrawRefusal::NotAdmitted(FileRefusal::Malformed));
    let mut poor = seat();
    refused(&mut b, &mut poor, survival, &entry, &dir, me, &pk, DrawRefusal::NoPaper);
    let mut full = seat();
    while full.inventory.add_item(ItemStack { item: Item::Block(block::DIRT), count: 64 }).is_none() {}
    full.offhand = Some(paper(1));
    refused(&mut b, &mut full, survival, &entry, &dir, me, &pk, DrawRefusal::NoRoom);
    let store = crate::plan_store::root_for_test();
    std::fs::create_dir_all(&store).unwrap();
    let fault = crate::fsync::tests::fail_directory_on_match(&store, 1);
    refused(&mut b, &mut s, survival, &entry, &dir, me, &pk, DrawRefusal::NotSaved);
    assert!(fault.failures() >= 1, "the store's write reached the failing sync");
    drop(fault);

    // The draw.
    let held = draw(&mut b, &mut s, survival, &entry, &dir, me).expect("drawn");
    assert_eq!(paper_held(&s), 1, "one paper");
    assert_eq!(plans(&s), vec![held.clone()], "one Plan, the drawn one");
    assert_eq!(held.name, name_of(&design_hash(&plan)), "washed: the generated name");
    assert!(!held.is_master, "not a Master");
    assert_eq!((design_hash(&held), held.mark), (design_hash(&plan), plan.mark), "the design and its mark");
    assert_eq!(checked_row(&b, &held).design_hash, design_hash(&plan), "the mark's row, here");
    assert!(b.plan_tables.makers.is_empty(), "a drawn Plan has no drawer here");
    assert_eq!(crate::plan_store::resolve(marker(&held)), Some(held.clone()), "the held body is stored");
    let entries = folio::load(&dir, me).entries().to_vec();
    assert_eq!(entries.len(), 1, "one entry for the design and mark");
    assert_eq!(entries[0], folio::entry_for(&held, held.mark, &b.plan_tables));
    assert_eq!(entries[0].marker, marker(&held), "now the drawn body");

    // Creative draws free.
    let mut c = seat();
    assert!(draw(&mut b, &mut c, PlayMode::Creative, &entry, &dir, me).is_ok());
    assert_eq!(plans(&c).len(), 1);
}

/// T3, T4 — a Plan drawn from the folio carries no hash that could confirm a private title: neither the folio
/// file nor the drawn Plan holds the typed name or the content hash of the named capture, and a derivative's
/// link to its named parent is rebuilt from the parent's design hash, as a file's is.
#[test]
fn a_folio_draw_carries_no_private_title_hash() {
    let _worlds = WorldsRootGuard::new("folio-title");
    let dir = root("folio-title");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "Moonlit Barn", &dir, me);
    let mut pending = lay(&mut a, 10, 3, block::OAK_PLANKS);
    pending.candidate.data.name = "Moonlit Barn Annexe".into();
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut Inventory::new_client(), pending, Some(&parent), &dir, me).committed_plan;
    crate::plan_store::remember(&child);
    let titles: Vec<[u8; 32]> = [&parent, &child]
        .iter()
        .flat_map(|p| p.derivation_chain.iter().map(|l| l.plan_hash))
        .chain([content_hash(&parent), content_hash(&child)])
        .collect();
    assert!(titles.contains(&child.derivation_chain[0].plan_hash), "the child's chain names its parent's title hash");

    let bytes = folio_bytes(&dir, &pk);
    for t in &titles {
        assert!(!contains(&bytes, t) && !contains(&bytes, hex::encode(t).as_bytes()), "no title hash in the folio");
    }
    assert!(!contains(&bytes, b"Moonlit"), "no typed name in the folio");

    let entries = folio::load(&dir, me).entries().to_vec();
    let child_entry = entries.iter().find(|e| e.design_hash == design_hash(&child)).expect("the child's entry").clone();
    assert_eq!(child_entry.ancestors.len(), 1, "the parent's mark set rides the entry");
    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    let held = draw(&mut b, &mut s, PlayMode::Survival, &child_entry, &dir, me).expect("drawn");
    for link in &held.derivation_chain {
        assert!(!titles.contains(&link.plan_hash), "no title hash survives the draw");
        assert!(link.author_npub.is_empty() && link.captured_at == 0);
    }
    assert_eq!(held.derivation_chain[0].plan_hash, link_hash(&design_hash(&parent)), "the parent by its design");
    assert_eq!(held.derivation_chain[1].plan_hash, link_hash(&design_hash(&child)), "its own by its design");
    assert!(!format!("{held:?}").contains("Moonlit"), "no typed name");
}

/// The client's pickup pass for seat 0 at `at` and seat 1 forty blocks east, once the drop's delay is over.
fn pickup(ecs: &mut hecs::World, at: Vec3, inv0: &mut Inventory, inv1: &mut Inventory) -> Vec<(usize, ItemStack)> {
    for _ in 0..200 {
        crate::entity::tick_item_lifetimes(ecs);
    }
    let mut players: Vec<(usize, Vec3, &mut Inventory)> = vec![(0, at, inv0), (1, at + Vec3::new(40.0, 0.0, 0.0), inv1)];
    crate::entity::tick_item_pickups(ecs, &mut players, |_| true)
}

/// Decision 8 — a gift (a Plan another seat dropped, picked up through the client's pickup pass) and a plaque
/// copy enter the folio of the persona of the seat that acquired them, with the mark set this world vouches for
/// (a plaque copy's from the plaque row's mark: its body is the keep's, which is never marked); a signed-out
/// seat acquiring either records nothing for anyone.
#[test]
fn a_gift_and_a_plaque_copy_enter_the_folio_of_the_right_persona() {
    let _worlds = WorldsRootGuard::new("folio-gift");
    let dir = root("folio-gift");
    let pk = persona();
    let owner_of = |seat: usize| if seat == 0 { Owner::Persona(pk) } else { Owner::SignedOut };

    // The gift: seat 1 (signed out) captures and drops it; seat 0 picks it up.
    let mut w = World::new();
    let gift = named_capture(&mut w, 0, 2, "For you", &dir, owner_of(1));
    assert_eq!(files_under(&dir), 0, "a signed-out capture keeps nothing");
    let mut ecs = hecs::World::new();
    let at = Vec3::new(0.0, 64.0, 0.0);
    crate::entity::spawn_item(&mut ecs, at, ItemStack { item: Item::Plan(Box::new(gift.clone())), count: 1 }, 1);
    let (mut inv0, mut inv1) = (Inventory::new(), Inventory::new());
    let grants = pickup(&mut ecs, at, &mut inv0, &mut inv1);
    assert_eq!(grants.iter().map(|g| g.0).collect::<Vec<_>>(), vec![0], "seat 0 picked it up");
    folio::note_pickups(&dir, &w.plan_tables, &grants, owner_of);
    let entries = folio::load(&dir, owner_of(0)).entries().to_vec();
    assert_eq!(entries, vec![folio::entry_for(&gift, gift.mark, &w.plan_tables)]);
    assert_eq!(entries[0].mark, Some(checked_row(&w, &gift).mark(gift.mark.unwrap())), "with its mark");

    // Seat 1 picks up a Plan: nobody's folio changes, nothing else is written.
    let other = named_capture(&mut w, 20, 3, "Mine", &dir, owner_of(1));
    let before = (folio_bytes(&dir, &pk), files_under(&dir));
    let mut ecs = hecs::World::new();
    let far = at + Vec3::new(40.0, 0.0, 0.0);
    crate::entity::spawn_item(&mut ecs, far, ItemStack { item: Item::Plan(Box::new(other)), count: 1 }, 1);
    let grants = pickup(&mut ecs, at, &mut inv0, &mut inv1);
    assert_eq!(grants.iter().map(|g| g.0).collect::<Vec<_>>(), vec![1], "seat 1 picked it up");
    folio::note_pickups(&dir, &w.plan_tables, &grants, owner_of);
    assert_eq!((folio_bytes(&dir, &pk), files_under(&dir)), before, "a signed-out seat records nothing");

    // The plaque copy: a plaque of a marked capture made in this world; seat 1, then seat 0, takes a copy.
    let mut h = host();
    super::plan_copy::clear(&mut h, (-2, 68, -3), (12, 100, 3));
    let built = named_capture(&mut h.server.world, 0, 3, "On the wall", &dir, owner_of(1));
    let cell = (8, 80, 8);
    let award = plaque(&mut h, &built, cell);
    assert_eq!((award.mark, h.server.world.architect_plaques[&cell].mark), (None, built.mark), "the row carries the mark");
    let registry = block::BlockRegistry::new();
    let mut held = Vec::new();
    for (index, owner) in [(1, owner_of(1)), (0, owner_of(0))] {
        let mut s = seat_at(cell);
        s.inventory.set_slot(0, Some(paper(1)));
        let shown = quote_of(&mut h, &mut s, PlayMode::Survival, cell).expect("a quote").shown();
        let seat = Seat { slot: &mut s, index, mode: PlayMode::Survival, web: false };
        assert_eq!(take_local(&mut h.server.world, &registry, seat, cell, shown), Ok(()));
        let recorded = folio::note_plaque_copy(&mut h.server.world, cell, &dir, owner);
        assert_eq!(recorded, index == 0, "only the signed-in seat's copy is recorded");
        held = plans(&s);
    }
    let entries = folio::load(&dir, owner_of(0)).entries().to_vec();
    assert_eq!(entries.len(), 2, "the gift and the plaque copy");
    let copy = &entries[1];
    assert_eq!(held.len(), 1);
    assert_eq!((copy.design_hash, copy.marker), (design_hash(&award), marker(&held[0])), "the copy as held");
    assert_eq!(copy.mark, Some(checked_row(&h.server.world, &built).mark(built.mark.unwrap())), "the plaque's mark set");
    assert_eq!(copy.name, name_of(&design_hash(&award)));
}

/// Ruling R-H3b1-2 (T1) — a plaque copy's ITEM carries the source Plan's mark key, as its folio entry does: the
/// mark rides the item. The copy keeps the keep body's design (so the row's mark verifies against it), stays
/// washed, and its body is stored under the marked item's marker. A plaque of an unmarked Plan, and a plaque
/// row naming a key whose row signed another design, give an unmarked copy.
#[test]
fn a_plaque_copy_item_carries_its_mark_key() {
    let _worlds = WorldsRootGuard::new("folio-plaque-mark");
    let dir = root("folio-plaque-mark");
    let mut h = host();
    super::plan_copy::clear(&mut h, (-2, 68, -3), (12, 100, 3));
    let built = named_capture(&mut h.server.world, 0, 3, "On the wall", &dir, Owner::SignedOut);
    let key = built.mark.expect("a capture is marked");
    let registry = block::BlockRegistry::new();
    let mut copy_at = |h: &mut crate::test_harness::TestHost, cell| {
        let mut s = seat_at(cell);
        s.inventory.set_slot(0, Some(paper(1)));
        let shown = quote_of(h, &mut s, PlayMode::Survival, cell).expect("a quote").shown();
        let seat = Seat { slot: &mut s, index: 0, mode: PlayMode::Survival, web: false };
        assert_eq!(take_local(&mut h.server.world, &registry, seat, cell, shown), Ok(()));
        let held = plans(&s);
        assert_eq!(held.len(), 1);
        held[0].clone()
    };
    let cell = (8, 80, 8);
    let award = plaque(&mut h, &built, cell);
    assert_eq!(award.mark, None, "the keep's body is unmarked");
    let copy = copy_at(&mut h, cell);
    assert_eq!(copy.mark, Some(key), "the item carries the plaque's mark key");
    assert_eq!(design_hash(&copy), design_hash(&award), "the same design");
    assert!(crate::plan_mark::verify_mark(&checked_row(&h.server.world, &copy).mark(key), &design_hash(&copy)), "its mark verifies");
    assert_eq!(copy.name, name_of(&design_hash(&award)), "washed");
    assert_eq!(crate::plan_store::resolve(marker(&copy)), Some(copy.clone()), "stored as held");

    // A plaque row whose key's row signed another design: the copy stays unmarked.
    let other = named_capture(&mut h.server.world, 0, 2, "Elsewhere", &dir, Owner::SignedOut);
    let cell2 = (8, 80, 4);
    plaque(&mut h, &built, cell2);
    h.server.world.architect_plaques.get_mut(&cell2).unwrap().mark = other.mark;
    assert_eq!(copy_at(&mut h, cell2).mark, None, "a key that never signed this design is not put on the copy");
    // A plaque of an unmarked Plan: unmarked.
    let cell3 = (8, 80, 0);
    plaque(&mut h, &built, cell3);
    h.server.world.architect_plaques.get_mut(&cell3).unwrap().mark = None;
    assert_eq!(copy_at(&mut h, cell3).mark, None);
}

/// S11b, S11-09 — another process (another copy of the game, signed in as the same persona) reading, changing
/// and replacing `file` while `ours` runs: it holds the advisory lock beside the file (`.<name>.lock`, what
/// `save::lock_beside` takes), reads the file, gives `ours` (on its own thread) a second to land, then writes
/// what it read with its own change, and lets go. With every writer taking that lock, `ours` waits, reads the
/// other's change and keeps it.
pub(super) fn race_another_process<S>(
    file: &std::path::Path,
    ours: impl FnOnce() + Send + 'static,
    read: impl FnOnce(&std::path::Path) -> S,
    write: impl FnOnce(&std::path::Path, S),
) {
    let dir = file.parent().expect("a folder");
    std::fs::create_dir_all(dir).unwrap();
    let name = file.file_name().expect("a name").to_string_lossy().into_owned();
    let held = std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(dir.join(format!(".{name}.lock"))).unwrap();
    held.lock().unwrap();
    let theirs = read(file);
    let (done, landed) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        ours();
        let _ = done.send(());
    });
    let _ = landed.recv_timeout(std::time::Duration::from_secs(1));
    write(file, theirs);
    drop(held);
    worker.join().expect("ours ran to the end");
}

/// S11b, S11-09 — two processes recording into one persona's folio from the same starting file both land.
#[test]
fn two_writers_from_one_starting_file_both_land() {
    let _worlds = WorldsRootGuard::new("s11b-two-folio-writers");
    let dir = root("two-folio-writers");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let first = named_capture(&mut a, 0, 2, "First", &dir, me);
    let ours = named_capture(&mut a, 10, 3, "Ours", &dir, Owner::SignedOut);
    let theirs = named_capture(&mut a, 20, 4, "Theirs", &dir, Owner::SignedOut);
    let [first, ours, theirs] = [&first, &ours, &theirs].map(|p| folio::entry_for(p, p.mark, &a.plan_tables));
    let path = folio::path(&dir, &pk);
    let (worlds, d, e) = (crate::save::worlds_root(), dir.clone(), ours.clone());
    let theirs_now = theirs.clone();
    race_another_process(
        &path,
        move || assert!(crate::save::with_worlds_root(&worlds, || folio::record(&d, me, e)), "ours is recorded"),
        |p| folio::Folio::read(p).expect("the folio reads"),
        |p, mut f| {
            f.insert(theirs_now);
            f.save(p).expect("theirs is written");
        },
    );
    let entries = folio::load(&dir, me).entries().to_vec();
    for (what, e) in [("the first", first), ("ours", ours), ("theirs", theirs)] {
        assert!(entries.iter().any(|x| x.design_hash == e.design_hash), "{what} is kept: {entries:?}");
    }
}

/// S11b, S11-09 — two processes keeping a new mark's secret in one persona's secrets file from the same
/// starting file both land.
#[test]
fn two_writers_of_one_secrets_file_both_land() {
    use crate::plan_mark::{fresh_secret, mark_plan, secrets_path, MarkSecrets};
    let dir = root("two-secret-writers");
    let pk = persona();
    let me = Owner::Persona(pk);
    let path = secrets_path(&dir, &pk);
    let mut seed = PlanData::debug_3x3_stone();
    assert!(mark_plan(&mut seed, &dir, me).expect("a mark").kept, "the file starts with one secret");
    let theirs = fresh_secret().expect("a secret");
    let their_key = theirs.key().expect("a key");
    let ours_key = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (d, slot) = (dir.clone(), ours_key.clone());
    race_another_process(
        &path,
        move || {
            let mut plan = PlanData::debug_3x3_stone();
            assert!(mark_plan(&mut plan, &d, me).expect("a mark").kept, "ours is kept");
            *slot.lock().unwrap() = plan.mark;
        },
        |p| MarkSecrets::read(p).expect("the file reads"),
        |p, mut s| {
            s.insert(their_key, theirs);
            s.save(p).expect("theirs is written");
        },
    );
    let kept = MarkSecrets::load(&path);
    let ours_key = ours_key.lock().unwrap().expect("ours was minted");
    assert!(kept.secret_for(&their_key).is_some(), "theirs is kept");
    assert!(kept.secret_for(&ours_key).is_some(), "ours is kept");
    assert!(kept.secret_for(&seed.mark.unwrap()).is_some() && kept.len() == 3, "and the first");
}

/// S11b G1, S11-09 — the lock file is opened for reading and writing (created, never truncated), not append
/// only: on Windows `File::lock` needs write access, which an append-only handle lacks, so every locked store
/// (mark secrets, the folio, refused marks) would fail to write there. A read through the returned handle is
/// what an append-only handle refuses on every platform.
#[test]
fn the_lock_beside_a_store_is_opened_for_reading_and_writing() {
    use std::io::{Read as _, Seek as _, Write as _};
    let dir = root("lock-read-write");
    let store = dir.join("store.txt");
    let lock = dir.join(".store.txt.lock");
    std::fs::write(&lock, b"kept").unwrap();
    {
        let mut held = crate::save::lock_beside(&store).expect("the lock is taken");
        let mut text = String::new();
        held.read_to_string(&mut text).expect("the lock file reads through the held handle");
        assert_eq!(text, "kept", "not truncated");
        held.seek(std::io::SeekFrom::Start(0)).unwrap();
        held.write_all(b"k").expect("and writes");
    }
    assert!(crate::save::lock_beside(&store).is_ok(), "let go when dropped");
}

/// S11b G1, S11-09 — two processes adding a line to one world's refused-marks file from the same starting
/// file both land.
#[test]
fn two_writers_of_one_refused_marks_file_both_land() {
    use crate::refused_marks::{self, Kept, Refused, Refusal};
    let dir = root("two-refused-writers");
    let path = refused_marks::path(&dir);
    let key = |b: u8| crate::plan_mark::MarkKey([b; 32]);
    std::fs::write(&path, "# the host's own note\n").unwrap();
    let p = path.clone();
    race_another_process(
        &path,
        move || assert!(refused_marks::add(&mut Kept::default(), &p, Refusal::Key(key(1))).is_ok(), "ours is added"),
        |p| std::fs::read_to_string(p).expect("the file reads"),
        |p, mut text| {
            text.push_str(&hex::encode(key(2).0));
            text.push('\n');
            std::fs::write(p, text).expect("theirs is written");
        },
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let list = Refused::parse(&text);
    assert!(list.refuses_key(&key(1)), "ours is kept: {text}");
    assert!(list.refuses_key(&key(2)), "theirs is kept: {text}");
    assert!(text.starts_with("# the host's own note\n"), "and the host's note: {text}");
}

/// S11b, S11-14 (ruling R15) — a capture whose body could not be stored adds no folio entry (the draw would
/// refuse it as "no longer on this computer"); with the store back, the next capture is recorded. The bag is
/// a seat's real one (`Inventory::new_client`), which stores the body as it goes in, before the record.
#[test]
fn a_capture_whose_body_could_not_be_stored_adds_no_folio_entry() {
    let _worlds = WorldsRootGuard::new("s11b-folio-unstored");
    let dir = root("folio-unstored");
    let pk = persona();
    let me = Owner::Persona(pk);
    let store = crate::plan_store::root_for_test();
    let _ = std::fs::remove_dir_all(&store);
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, b"a file where the store's folder goes").unwrap();
    let mut a = World::new();
    let mut pending = lay(&mut a, 0, 2, block::STONE);
    pending.candidate.data.name = "Unstored".into();
    let plan = commit(&mut a, &mut Inventory::new_client(), pending, None, &dir, me).committed_plan;
    assert_eq!(crate::plan_store::resolve(marker(&plan)), None, "the body was not stored");
    assert!(folio::load(&dir, me).entries().is_empty(), "no entry for a body this computer does not hold");
    std::fs::remove_file(&store).unwrap();
    named_capture(&mut a, 10, 3, "Stored", &dir, me);
    assert_eq!(folio::load(&dir, me).entries().len(), 1, "with the store back, a capture is recorded");
}
