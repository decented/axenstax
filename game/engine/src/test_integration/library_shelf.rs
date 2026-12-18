//! A Library's shelf (Spec W §3.7a), the authority's side: who may leave a drawing and take one down, what a copy
//! is, and the shelf in a save, an export, a fork and a sleeping world. The rows of `docs/testing/library-custody.md`
//! these meet are named there. The handover's half is in `handover::checkpoint::tests`.

use std::path::Path;

use super::plan_keep_save::{fresh, open_as, reopen, saved, write_saved};
use super::plan_tables::{capture, capture_row, checked_row, commit, lay, persona, root};
use crate::block::{self, BlockId};
use crate::persona_store::Owner;
use crate::places::state::{PlaceKey, PlaceKind};
use crate::plan::{PendingCapture, PlanData, PlanLicense};
use crate::plan_keep::{self, KeepRole, ShareForTest};
use crate::plan_mark::{self, ShelfProof};
use crate::plan_tables::SavedTable;
use crate::plan_wash::{design_hash, name_of, washed};
use crate::save::{WorldMeta, WorldsRootGuard};
use crate::works::library_shelf::proof::{self, leave_as_local_seat};
use crate::works::library_shelf::{self as shelf, Library, Price, Remover, ShelfAt, ShelfRefusal};
use crate::world::World;

mod limits;

const AT: ShelfAt = ShelfAt { place: PlaceKey { cx: 2, cz: -3 }, incarnation: 4 };
/// A raised lesser Library in a Place that is alive.
const LESSER: Library = Library { at: AT, standing: true, alive: true, capacity: shelf::LESSER_DRAWINGS };

fn ecs() -> hecs::World {
    hecs::World::new()
}

fn leave(w: &mut World, library: &Library, dir: &Path, pk: [u8; 32], plan: &PlanData) -> Result<(), ShelfRefusal> {
    let left = leave_as_local_seat(w, &ecs(), library, dir, Owner::Persona(pk), plan)?;
    shelf::settle(w, left);
    Ok(())
}

fn names(w: &World, library: &Library) -> Vec<String> {
    shelf::list(w, library, None).unwrap().into_iter().map(|l| l.name).collect()
}

fn ask(w: &mut World, plan: &PlanData, pk: [u8; 32]) -> ShelfProof {
    proof::ask_to_leave(w, &ecs(), &LESSER, plan, pk).expect("a challenge")
}

/// A capture of a row of `n` blocks of `top` at `x0`, by the persona `pk`: each (n, top) is its own design.
fn drawn(w: &mut World, x0: i32, n: i32, top: BlockId, dir: &Path, pk: [u8; 32]) -> PlanData {
    capture_row(w, x0, n, top, dir, Owner::Persona(pk))
}

fn holds_bytes(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

// ── Leaving ─────────────────────────────────────────────────────────

/// Rules 1 and 9 — nothing reaches a shelf by being built; the maker's own press puts it there, and only once its
/// save has committed. A save that failed leaves nothing, and nothing in the world's share.
#[test]
fn a_makers_own_drawing_is_on_the_shelf_once_its_save_commits() {
    let dir = root("shelf-leave");
    let (mut w, pk) = (World::new(), persona());
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let design = design_hash(&plan);
    plan_keep::install_built(&mut w, (0, 90, 0), &plan);
    assert_eq!(shelf::list(&w, &LESSER, Some(&pk)), Ok(Vec::new()), "a finished building reaches no shelf");
    plan_keep::retire_cell(&mut w, (0, 90, 0));
    assert!(w.plan_keep.is_empty());

    let left = leave_as_local_seat(&mut w, &ecs(), &LESSER, &dir, Owner::Persona(pk), &plan).expect("left");
    assert_eq!(shelf::list(&w, &LESSER, Some(&pk)), Ok(Vec::new()), "not before the save");
    assert_eq!(shelf::copy_source(&mut w, &LESSER, &design), Err(ShelfRefusal::NotOnShelf));
    assert_eq!(shelf::take_down(&mut w, AT, &design, Remover::Owner).err(), Some(ShelfRefusal::NotOnShelf));
    shelf::withdraw(&mut w, left);
    assert!(w.plan_keep.is_empty(), "the save failed: no row and no body");

    leave(&mut w, &LESSER, &dir, pk, &plan).expect("left again");
    let listed = shelf::list(&w, &LESSER, Some(&pk)).unwrap();
    assert_eq!(listed, vec![shelf::Listed { design, name: name_of(&design), after: None, yours: true }]);
    assert!(!shelf::list(&w, &LESSER, Some(&persona())).unwrap()[0].yours);
    assert!(!shelf::list(&w, &LESSER, None).unwrap()[0].yours);
    assert_eq!(w.plan_keep.stored(&crate::plan::marker(&washed(&plan))).map(<[u8]>::to_vec), Some(super::plan_keep_save::blob(&washed(&plan))));
}

/// Rules 1, 7 and 8 — each refusal, and that a refused press keeps nothing.
#[test]
fn leaving_is_refused_for_each_reason() {
    let dir = root("shelf-refused");
    let (mut w, pk) = (World::new(), persona());
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let refused = |w: &mut World, library: Library, p: &PlanData, who: Owner, why: ShelfRefusal| {
        let before = w.plan_keep.bodies().count();
        assert_eq!(leave_as_local_seat(w, &ecs(), &library, &dir, who, p).err(), Some(why));
        assert_eq!(w.plan_keep.bodies().count(), before, "{why:?}: nothing is kept");
        assert_eq!(w.plan_keep.shelves().open_challenges(), 0, "{why:?}: no challenge is left open");
    };
    let me = Owner::Persona(pk);
    let mut copy = plan.clone();
    copy.is_master = false;
    refused(&mut w, LESSER, &copy, me, ShelfRefusal::Copy);
    let mut unmarked = plan.clone();
    unmarked.mark = None;
    refused(&mut w, LESSER, &unmarked, me, ShelfRefusal::NoMark);
    refused(&mut w, Library { alive: false, ..LESSER }, &plan, me, ShelfRefusal::Quiet);
    refused(&mut w, Library { standing: false, ..LESSER }, &plan, me, ShelfRefusal::NoLibrary);
    let mut empty = plan.clone();
    empty.cells.clear();
    refused(&mut w, LESSER, &empty, me, ShelfRefusal::NotKeepable);
    // The holder of somebody else's marked Plan, Master bit and all, has no secret for it. Nor has a signed-out seat.
    refused(&mut w, LESSER, &plan, Owner::Persona(persona()), ShelfRefusal::NotYours);
    refused(&mut w, LESSER, &plan, Owner::SignedOut, ShelfRefusal::NotYours);
    let signed_out = capture(&mut w, 10, block::DIRT, &dir, Owner::SignedOut);
    refused(&mut w, LESSER, &signed_out, me, ShelfRefusal::NotYours);
    // The mark of another design.
    let mut wrong = drawn(&mut w, 20, 5, block::OAK_PLANKS, &dir, pk);
    wrong.mark = plan.mark;
    refused(&mut w, LESSER, &wrong, me, ShelfRefusal::Failed);
    {
        let _share = ShareForTest::set(8);
        refused(&mut w, LESSER, &plan, me, ShelfRefusal::WorldFull);
    }
    for role in [KeepRole::Off, KeepRole::Asleep] {
        w.plan_keep.set_role(role);
        refused(&mut w, LESSER, &plan, me, ShelfRefusal::NotKeptHere);
    }
    w.plan_keep.set_role(KeepRole::Keeps);

    leave(&mut w, &LESSER, &dir, pk, &plan).expect("and then it is left");
    refused(&mut w, LESSER, &plan, me, ShelfRefusal::AlreadyHere);
    // The same design drawn again has a mark of its own, and is still one drawing.
    let again = capture(&mut w, 30, block::STONE, &dir, Owner::Persona(pk));
    assert_ne!(again.mark, plan.mark);
    refused(&mut w, LESSER, &again, me, ShelfRefusal::AlreadyHere);
}

/// Rule 8 — a lesser Library holds 16, and the full one it becomes keeps them and takes more. A shelf over its size
/// (a full Library broken, a lesser one raised) keeps every drawing and takes no new one.
#[test]
fn a_shelf_holds_what_its_library_can() {
    let dir = root("shelf-size");
    let (mut w, pk) = (World::new(), persona());
    let mut plans: Vec<PlanData> = Vec::new();
    for i in 0..=shelf::LESSER_DRAWINGS {
        let (n, top) = (2 + (i / 2) as i32, if i % 2 == 0 { block::STONE } else { block::DIRT });
        plans.push(drawn(&mut w, 20 * i as i32, n, top, &dir, pk));
    }
    for p in &plans[..shelf::LESSER_DRAWINGS] {
        leave(&mut w, &LESSER, &dir, pk, p).expect("room");
    }
    let last = &plans[shelf::LESSER_DRAWINGS];
    assert_eq!(leave(&mut w, &LESSER, &dir, pk, last), Err(ShelfRefusal::ShelfFull));
    let full = Library { capacity: shelf::FULL_DRAWINGS, ..LESSER };
    assert_eq!(names(&w, &full), names(&w, &LESSER), "the full Library keeps the shelf");
    leave(&mut w, &full, &dir, pk, last).expect("and has room");
    assert_eq!(names(&w, &LESSER).len(), shelf::LESSER_DRAWINGS + 1);
    shelf::take_down(&mut w, AT, &design_hash(&plans[0]), Remover::Owner).unwrap();
    assert_eq!(leave(&mut w, &LESSER, &dir, pk, &plans[0]), Err(ShelfRefusal::ShelfFull));
}

// ── The proof ───────────────────────────────────────────────────────

/// A signature answers once, for what it was asked: an old one, one for another Keep, another Place, another
/// persona, another act or "Show this is mine" keeps nothing, and each wrong answer uses its challenge up.
#[test]
fn a_proof_answers_its_own_challenge_once() {
    let dir = root("shelf-proof");
    let (pk, other) = (persona(), persona());
    let me = Owner::Persona(pk);
    let (mut w, mut elsewhere) = (World::new(), World::new());
    let plan = capture(&mut w, 0, block::STONE, &dir, me);
    let (mark, design) = (plan.mark.unwrap(), design_hash(&plan));

    // Replayed, after the drawing it left has come down.
    let p = ask(&mut w, &plan, pk);
    let sig = proof::sign(&dir, me, &p).unwrap();
    let left = proof::leave(&mut w, &ecs(), &LESSER, &plan, pk, &p.nonce, &sig).expect("the maker's own answer");
    shelf::settle(&mut w, left);
    shelf::take_down(&mut w, AT, &design, Remover::Persona(pk)).unwrap();
    let replay = proof::leave(&mut w, &ecs(), &LESSER, &plan, pk, &p.nonce, &sig);
    assert_eq!(replay.err(), Some(ShelfRefusal::Stale));

    // Each wrong answer, to a challenge of its own. The right answer no longer works after it.
    let wrong = |w: &mut World, make: &mut dyn FnMut(ShelfProof) -> [u8; 64]| {
        let p = ask(w, &plan, pk);
        let bad = make(p);
        assert_eq!(proof::leave(w, &ecs(), &LESSER, &plan, pk, &p.nonce, &bad).err(), Some(ShelfRefusal::Failed));
        let good = proof::sign(&dir, me, &p).unwrap();
        assert_eq!(proof::leave(w, &ecs(), &LESSER, &plan, pk, &p.nonce, &good).err(), Some(ShelfRefusal::Stale));
        assert!(w.plan_keep.is_empty(), "nothing is kept");
    };
    wrong(&mut w, &mut |_| sig);
    wrong(&mut w, &mut |_| {
        let there = ask(&mut elsewhere, &plan, pk);
        proof::sign(&dir, me, &there).unwrap()
    });
    let sign_as = |p: ShelfProof| proof::sign(&dir, Owner::Persona(p.persona), &p).unwrap();
    wrong(&mut w, &mut |p| sign_as(ShelfProof { place: PlaceKey::new(9, 9), ..p }));
    wrong(&mut w, &mut |p| sign_as(ShelfProof { incarnation: 5, ..p }));
    wrong(&mut w, &mut |p| sign_as(ShelfProof { act: plan_mark::ShelfAct::TakeDown, ..p }));
    wrong(&mut w, &mut |p| sign_as(ShelfProof { world_session: [1; 32], ..p }));
    wrong(&mut w, &mut |p| sign_as(ShelfProof { design_hash: [1; 32], ..p }));
    // "Show this is mine" over the same nonce, mark, design, session and persona.
    let secrets = plan_mark::MarkSecrets::load(&plan_mark::secrets_path(&dir, &pk));
    let secret = secrets.secret_for(&mark).unwrap();
    wrong(&mut w, &mut |p| plan_mark::sign_claim(secret, &p.nonce, &p.design_hash, &p.world_session, &p.persona).unwrap());

    // And the reverse: permission to leave is no claim.
    let c = crate::plan_claim::challenge(&mut w, mark, design, pk).unwrap();
    for act in [plan_mark::ShelfAct::Leave, plan_mark::ShelfAct::TakeDown] {
        let as_leave = ShelfProof {
            act, nonce: c.nonce, mark, design_hash: design, world_session: c.world_session,
            place: AT.place, incarnation: AT.incarnation, persona: pk,
        };
        let sig = plan_mark::sign_shelf(secret, &as_leave).unwrap();
        assert!(!plan_mark::verify_claim(&mark, &c.nonce, &design, &c.world_session, &pk, &sig));
    }

    // Another persona neither answers this one's challenge nor uses this one's signature.
    let p = ask(&mut w, &plan, pk);
    let sig = proof::sign(&dir, me, &p).unwrap();
    assert_eq!(proof::leave(&mut w, &ecs(), &LESSER, &plan, other, &p.nonce, &sig).err(), Some(ShelfRefusal::Stale));
    let theirs = ask(&mut w, &plan, other);
    assert_eq!(proof::sign(&dir, me, &theirs), Err(ShelfRefusal::NotYours), "a persona signs only its own request");
    assert_eq!(proof::leave(&mut w, &ecs(), &LESSER, &plan, other, &theirs.nonce, &sig).err(), Some(ShelfRefusal::Failed));
    assert!(w.plan_keep.is_empty());
}

/// The answer is judged again: the place went quiet, the Library fell, or the Plan is not the one asked about. And a
/// persona has one challenge open, so asking over and over pushes out nobody else's.
#[test]
fn an_answer_is_judged_as_things_are_now() {
    let dir = root("shelf-now");
    let (mut w, pk, other) = (World::new(), persona(), persona());
    let me = Owner::Persona(pk);
    let plan = capture(&mut w, 0, block::STONE, &dir, me);
    let second = capture(&mut w, 10, block::DIRT, &dir, me);
    let cases = [
        (Library { alive: false, ..LESSER }, &plan, ShelfRefusal::Quiet),
        (Library { standing: false, ..LESSER }, &plan, ShelfRefusal::NoLibrary),
        (LESSER, &second, ShelfRefusal::Failed),
        (Library { at: ShelfAt { incarnation: 5, ..AT }, ..LESSER }, &plan, ShelfRefusal::Failed),
    ];
    for (library, offered, why) in cases {
        let p = ask(&mut w, &plan, pk);
        let sig = proof::sign(&dir, me, &p).unwrap();
        assert_eq!(proof::leave(&mut w, &ecs(), &library, offered, pk, &p.nonce, &sig).err(), Some(why));
    }
    assert!(w.plan_keep.is_empty());

    let mine = ask(&mut w, &plan, pk);
    for _ in 0..2 * proof::MAX_OPEN {
        ask(&mut w, &plan, other);
    }
    assert_eq!(w.plan_keep.shelves().open_challenges(), 2);
    let sig = proof::sign(&dir, me, &mine).unwrap();
    assert!(proof::leave(&mut w, &ecs(), &LESSER, &plan, pk, &mine.nonce, &sig).is_ok(), "still open");
}

// ── Building on what they find ──────────────────────────────────────

/// The Plan a seat holding `held` would be offered as the parent of a capture of `n` blocks of stone at `x0`.
fn offered_parent(w: &mut World, x0: i32, n: i32, held: &PlanData) -> Option<PendingCapture> {
    let mut bag = crate::inventory::Inventory::new_client();
    bag.add_item(crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(held.clone())), count: 1 });
    let pending = PendingCapture::begin(lay(w, x0, n, block::STONE).candidate, &bag);
    pending.parent_match.is_some().then_some(pending)
}

/// Rule 3 — a Library copy is the parent of a new capture, which is the visitor's own and says what it came after;
/// the visitor can leave that in turn. The copy itself is no Master and cannot be left. A plaque copy of the same
/// design, and a plaque copy of a building made from the Library copy, offer no parent.
#[test]
fn a_library_copy_can_be_a_parent_and_a_plaque_copy_cannot() {
    let dir = root("shelf-parent");
    let (mut w, maker, visitor) = (World::new(), persona(), persona());
    let plan = drawn(&mut w, 0, 3, block::STONE, &dir, maker);
    let design = design_hash(&plan);
    leave(&mut w, &LESSER, &dir, maker, &plan).unwrap();
    let copy = shelf::copy_source(&mut w, &LESSER, &design).expect("a copy");
    assert_eq!((design_hash(&copy), copy.mark, copy.is_master), (design, plan.mark, false));
    assert_eq!(copy.license, PlanLicense::LibraryCopy);
    assert!(copy.author_npub.is_empty() && copy.name == name_of(&design), "two words and no person");

    for who in [visitor, maker] {
        let r = leave_as_local_seat(&mut w, &ecs(), &Library { at: ShelfAt { incarnation: 9, ..AT }, ..LESSER }, &dir, Owner::Persona(who), &copy);
        assert_eq!(r.err(), Some(ShelfRefusal::Copy));
    }
    use crate::vendor::{plan_listing_allowed, VendorMode};
    assert!(!plan_listing_allowed(VendorMode::SellPlanMaster, &copy), "never sold as a Master");

    let mut pending = offered_parent(&mut w, 20, 4, &copy).expect("the Library copy is offered as the parent");
    assert!(pending.mark_as_derivative);
    let mut bag = crate::inventory::Inventory::new_client();
    bag.add_item(crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(copy.clone())), count: 1 });
    let parent = pending.take_parent(&bag).expect("still held");
    let pending = PendingCapture { mark_as_derivative: true, ..pending };
    let child = commit(&mut w, &mut bag, pending, Some(&parent), &dir, Owner::Persona(visitor)).committed_plan;
    assert!(child.is_master && child.mark != plan.mark, "the new drawing is the visitor's own");
    assert_eq!(child.license, PlanLicense::default());
    assert_eq!(checked_row(&w, &child).ancestors.iter().flatten().map(|(d, _)| *d).collect::<Vec<_>>(), vec![design]);
    leave(&mut w, &LESSER, &dir, visitor, &child).expect("and may be left in turn");
    let listed = shelf::list(&w, &LESSER, None).unwrap();
    let after: Vec<_> = listed.iter().map(|l| (l.design, l.after.clone())).collect();
    assert!(after.contains(&(design_hash(&child), Some(name_of(&design)))) && after.contains(&(design, None)), "{after:?}");

    // The same design from a plaque, and from the plaque of a building made from the Library copy.
    for (cell, built) in [((0, 90, 0), &plan), ((9, 90, 0), &copy)] {
        plan_keep::install_built(&mut w, cell, built);
        let body = crate::plan_copy::body_for(&mut w, cell).expect("a plaque keeps its Plan");
        let plaque_copy = crate::plan_copy::with_plaque_mark(&w, cell, body);
        assert_eq!(design_hash(&plaque_copy), design);
        assert!(offered_parent(&mut w, 40 + cell.0, 4, &plaque_copy).is_none(), "a plaque copy keeps its limits");
    }
}

/// A Library copy carries its permission through the ways a Plan is stored, and an ordinary Plan's bytes have not
/// moved.
#[test]
fn a_library_copy_survives_storage() {
    let mut copy = washed(&PlanData::debug_3x3_stone());
    let ordinary = bincode::serialize(&copy).unwrap();
    copy.license = PlanLicense::LibraryCopy;
    let bytes = bincode::serialize(&copy).unwrap();
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), copy);
    assert_eq!(serde_json::from_str::<PlanData>(&serde_json::to_string(&copy).unwrap()).unwrap(), copy);
    assert_eq!(bytes.len(), ordinary.len(), "one changed value, no new field");
    assert_eq!(design_hash(&copy), design_hash(&washed(&copy)), "and the design is the same one");
}

/// The right to be a parent stays with the copy in the bag. One saved to a file and opened again has the ordinary
/// limits, and a hand-made file that claims the right gets none.
#[test]
fn a_file_neither_carries_nor_grants_the_library_right() {
    use crate::plan_file::{self, Incoming};
    let dir = root("shelf-file");
    let (mut w, pk) = (World::new(), persona());
    let plan = drawn(&mut w, 0, 3, block::STONE, &dir, pk);
    leave(&mut w, &LESSER, &dir, pk, &plan).unwrap();
    let copy = shelf::copy_source(&mut w, &LESSER, &design_hash(&plan)).unwrap();
    assert!(copy.may_be_parent(), "the positive control");

    let path = dir.join("copy.axeplan");
    plan_file::write_file(&path, &plan_file::encode(&copy, &w.plan_tables).unwrap()).unwrap();
    let saved = plan_file::open(&path).expect("opens");
    assert_eq!(saved.mark.map(|m| m.key), plan.mark, "still its maker's Plan");

    let by_hand = plan_file::encode_incoming(&Incoming { plan: copy.clone(), mark: None, ancestors: Vec::new() }).unwrap();
    let claims = plan_file::decode(&by_hand).unwrap();
    assert_eq!(claims.plan.license, PlanLicense::LibraryCopy, "the file does claim it");

    for (what, admitted) in [("saved", saved), ("hand-made", plan_file::admit(claims).expect("admitted"))] {
        let held = plan_file::record(&mut w, admitted);
        assert_eq!(design_hash(&held), design_hash(&copy), "{what}");
        assert_eq!((held.license, held.may_be_parent()), (PlanLicense::default(), false), "{what}");
    }
}

// ── Changing their mind ─────────────────────────────────────────────

/// Rule 5 — the recorded persona or the owner takes a drawing down; a founder or anyone else does not. Copies
/// already held, buildings and their plaques stay as they were.
#[test]
fn only_the_maker_or_the_owner_takes_a_drawing_down() {
    let dir = root("shelf-down");
    let (mut w, pk, founder) = (World::new(), persona(), persona());
    let plan = drawn(&mut w, 0, 3, block::STONE, &dir, pk);
    let design = design_hash(&plan);
    leave(&mut w, &LESSER, &dir, pk, &plan).unwrap();
    let held = shelf::copy_source(&mut w, &LESSER, &design).unwrap();
    plan_keep::install_built(&mut w, (0, 90, 0), &held);

    assert_eq!(shelf::take_down(&mut w, AT, &design, Remover::Persona(founder)).err(), Some(ShelfRefusal::NotAllowed));
    let p = proof::ask_to_take_down(&mut w, AT, &design, founder).unwrap();
    assert_eq!(proof::sign(&dir, Owner::Persona(founder), &p), Err(ShelfRefusal::NotYours));
    assert_eq!(names(&w, &LESSER).len(), 1, "still there");

    let taken = shelf::take_down(&mut w, AT, &design, Remover::Persona(pk)).expect("the maker");
    assert_eq!(shelf::copy_source(&mut w, &LESSER, &design), Err(ShelfRefusal::NotOnShelf), "new copies stop");
    assert!(offered_parent(&mut w, 20, 4, &held).is_some(), "a copy already held still works");
    assert!(crate::plan_copy::body_for(&mut w, (0, 90, 0)).is_ok(), "and the building's plaque");
    shelf::put_back(&mut w, taken);
    assert!(shelf::list(&w, &LESSER, Some(&pk)).unwrap()[0].yours, "the save failed: as it was");
    shelf::take_down(&mut w, AT, &design, Remover::Owner).expect("the owner");
    assert!(names(&w, &LESSER).is_empty());
}

/// Rule 5 — a maker who signed in as another persona shows the drawing is theirs with the Plan's own secret; a proof
/// for leaving does not do.
#[test]
fn a_maker_under_another_persona_proves_it() {
    let dir = root("shelf-other-persona");
    let (mut w, pk, also) = (World::new(), persona(), persona());
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let design = design_hash(&plan);
    leave(&mut w, &LESSER, &dir, pk, &plan).unwrap();
    let to = plan_mark::secrets_path(&dir, &also);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::copy(plan_mark::secrets_path(&dir, &pk), &to).unwrap();

    assert_eq!(shelf::take_down(&mut w, AT, &design, Remover::Persona(also)).err(), Some(ShelfRefusal::NotAllowed));
    let p = proof::ask_to_take_down(&mut w, AT, &design, also).unwrap();
    let leave_sig = proof::sign(&dir, Owner::Persona(also), &ShelfProof { act: plan_mark::ShelfAct::Leave, ..p }).unwrap();
    assert_eq!(proof::take_down(&mut w, also, &p.nonce, &leave_sig).err(), Some(ShelfRefusal::Failed));
    let p = proof::ask_to_take_down(&mut w, AT, &design, also).unwrap();
    let sig = proof::sign(&dir, Owner::Persona(also), &p).unwrap();
    proof::take_down(&mut w, also, &p.nonce, &sig).expect("proved");
    assert!(w.plan_keep.is_empty());
    assert_eq!(proof::take_down(&mut w, also, &p.nonce, &sig).err(), Some(ShelfRefusal::Stale));
}

// ── Bodies, places and order ────────────────────────────────────────

/// One body for a plaque and any number of shelves: it outlives the last plaque while a shelf names it and goes with
/// the last name, whichever that is. A damaged body takes its drawings with it.
#[test]
fn a_body_stays_while_a_plaque_or_a_shelf_names_it() {
    let dir = root("shelf-body");
    let (mut w, pk) = (World::new(), persona());
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let (design, marker) = (design_hash(&plan), crate::plan::marker(&washed(&plan)));
    let elsewhere = Library { at: ShelfAt { place: PlaceKey::new(40, 40), incarnation: 1 }, ..LESSER };
    let cell = (0, 90, 0);
    plan_keep::install_built(&mut w, cell, &plan);
    leave(&mut w, &LESSER, &dir, pk, &plan).unwrap();
    leave(&mut w, &elsewhere, &dir, pk, &plan).unwrap();
    assert_eq!(w.plan_keep.bodies().count(), 1, "one body between them");

    plan_keep::retire_cell(&mut w, cell);
    assert_eq!(design_hash(&shelf::copy_source(&mut w, &LESSER, &design).unwrap()), design, "after its last plaque");
    shelf::take_down(&mut w, AT, &design, Remover::Owner).unwrap();
    assert!(w.plan_keep.stored(&marker).is_some(), "the other Library still names it");
    plan_keep::install_built(&mut w, cell, &plan);
    shelf::take_down(&mut w, elsewhere.at, &design, Remover::Owner).unwrap();
    assert!(w.plan_keep.stored(&marker).is_some(), "the plaque still names it");
    plan_keep::retire_cell(&mut w, cell);
    assert!(w.plan_keep.is_empty());

    leave(&mut w, &LESSER, &dir, pk, &plan).unwrap();
    w.plan_keep.store_raw(marker, Box::new([1, 2, 3]));
    assert_eq!(shelf::copy_source(&mut w, &LESSER, &design), Err(ShelfRefusal::NotOnShelf));
    assert!(names(&w, &LESSER).is_empty() && w.plan_keep.is_empty(), "never offered again");
}

/// Rule 7 — a copy is free while the place is alive and one paper while it is quiet. Drawings stay through a quiet
/// place and a broken Library, and go only when the Place itself has been forgotten.
#[test]
fn drawings_outlast_a_quiet_place_and_a_broken_library() {
    let dir = root("shelf-quiet");
    let (mut w, pk) = (World::new(), persona());
    let key = PlaceKey::new(2, -3);
    let incarnation = w.places.found_hearth(key, None, (35, 64, -45), 1).unwrap();
    let here = Library { at: ShelfAt { place: key, incarnation }, ..LESSER };
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let design = design_hash(&plan);
    leave(&mut w, &here, &dir, pk, &plan).unwrap();

    let quiet = Library { alive: false, ..here };
    assert_eq!((shelf::price(&here), shelf::price(&quiet)), (Price::Free, Price::OnePaper));
    assert!(shelf::copy_source(&mut w, &quiet, &design).is_ok());
    let broken = Library { standing: false, ..here };
    assert_eq!(shelf::list(&w, &broken, None), Err(ShelfRefusal::NoLibrary));
    assert_eq!(shelf::copy_source(&mut w, &broken, &design), Err(ShelfRefusal::NoLibrary));
    assert_eq!(names(&w, &here).len(), 1, "the next Library there has it");

    let before = shelf::shelved_places(&w);
    assert_eq!(before, vec![here.at]);
    w.places.remove_place(key, 5);
    w.places.expire_removed(6);
    shelf::drop_ended(&mut w, &before);
    assert_eq!(names(&w, &here).len(), 1, "a Hearth broken today may be set again");
    w.places.expire_removed(8);
    shelf::drop_ended(&mut w, &before);
    assert!(w.plan_keep.is_empty(), "the Place is gone, and the world has its room back");
    assert!(w.places.places.get(&key).is_none_or(|p| p.kind != PlaceKind::Removed));
}

/// The step that forgets a removed Place drops its shelf, and a table that never held the Place drops nothing.
#[test]
fn the_places_step_drops_the_shelf_of_a_place_it_forgets() {
    let _g = WorldsRootGuard::new("library-shelf-step");
    let dir = root("shelf-step");
    let pk = persona();
    let mut h = fresh("w");
    let w = &mut h.server.world;
    w.pace = 1;
    let key = PlaceKey::new(2, -3);
    let incarnation = w.places.found_hearth(key, None, (35, 64, -45), 0).unwrap();
    let here = Library { at: ShelfAt { place: key, incarnation }, ..LESSER };
    let plan = capture(w, 0, block::STONE, &dir, Owner::Persona(pk));
    leave(w, &here, &dir, pk, &plan).unwrap();
    leave(w, &LESSER, &dir, pk, &plan).expect("a shelf whose Place this table does not hold");
    w.places.remove_place(key, 0);
    if let Some(p) = w.places.places.get_mut(&key) {
        p.removed_lived_day = 0;
    }
    let mut record = w.use_record.to_saved().unwrap_or_default();
    record.lived_day = crate::places::state::REMOVED_KEPT_DAYS;
    w.use_record = crate::use_record::UseRecord::from_saved(&record);
    h.tick(2 * crate::places::step::STEP_TICKS as u32);
    let w = &h.server.world;
    assert!(!w.places.places.contains_key(&key), "the step forgot the Place");
    assert!(names(w, &here).is_empty());
    assert_eq!(names(w, &LESSER).len(), 1);
}

/// Rule 4 — the order is by name, whatever order they were left in and however often one is copied.
#[test]
fn the_order_says_nothing_about_use() {
    let dir = root("shelf-order");
    let (mut a, mut b, pk) = (World::new(), World::new(), persona());
    let plans: Vec<PlanData> = (2..7).map(|n| drawn(&mut a, 20 * n, n, block::STONE, &dir, pk)).collect();
    for p in &plans {
        leave(&mut a, &LESSER, &dir, pk, p).unwrap();
    }
    for p in plans.iter().rev() {
        leave(&mut b, &LESSER, &dir, pk, p).unwrap();
    }
    for _ in 0..5 {
        shelf::copy_source(&mut b, &LESSER, &design_hash(&plans[3])).unwrap();
    }
    let order = names(&a, &LESSER);
    assert_eq!(order, names(&b, &LESSER));
    assert!(order.is_sorted());
}

/// The shelf's words: no money, no praise and nothing the places' copy may not say.
#[test]
fn the_shelfs_words_pass_the_copy_rules() {
    use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS, PLACE_COPY_BANNED};
    use ShelfRefusal as R;
    let all = [
        R::NotKeptHere, R::NoLibrary, R::Quiet, R::Copy, R::NoMark, R::NotKeepable, R::AlreadyHere, R::ShelfFull,
        R::WorldFull, R::NotYours, R::Stale, R::Failed, R::NoNonce, R::NotOnShelf, R::NotAllowed,
        R::NotSaved, R::MakersShare, R::ShelvesFull, R::SharedSpot, R::MarksFull,
    ];
    use crate::item_actions::ItemNote as N;
    use shelf::view;
    let notes = [N::DrawingStays, N::NotYourDrawing, N::InAMoment].map(|n| n.toast().expect("said"));
    let lines = all
        .iter()
        .map(|r| r.words())
        .chain([shelf::STILL_HERE, shelf::LEAVE_MEANS, shelf::TAKE_DOWN_MEANS])
        .chain([view::QUIET, view::SIGN_IN_TO_LEAVE, view::LEAVE_WHERE_ALWAYS_ON, view::LOOK_ONLY])
        .chain(notes)
        .chain([crate::works_shelf_client::LEFT, crate::works_shelf_client::TAKEN_DOWN, crate::works_plaque_ui::LOOK_AT_THE_SHELF])
        .chain([crate::works_shelf_game::FIRST_VISITOR, crate::works_shelf_game::FIRST_LEAVES, crate::works_shelf_game::ON_THE_DESKTOP])
        .chain(crate::works_shelf_ui::WORDS);
    for line in lines {
        assert!(banned_in(line, BANNED_MONEY_WORDS).is_empty() && banned_in(line, PLACE_COPY_BANNED).is_empty(), "{line}");
        for word in ["thank", "popular", "licence", "license", "contribute"] {
            assert!(!line.to_lowercase().contains(word), "{line}");
        }
    }
}

// ── In a save ───────────────────────────────────────────────────────

/// A saved world "w" whose shelf holds two drawings no plaque names, left by one maker.
fn saved_library(dir: &Path) -> ([u8; 32], PlanData, PlanData) {
    let pk = persona();
    let mut h = fresh("w");
    let w = &mut h.server.world;
    let a = capture(w, 0, block::STONE, dir, Owner::Persona(pk));
    let b = capture(w, 10, block::DIRT, dir, Owner::Persona(pk));
    leave(w, &LESSER, dir, pk, &a).unwrap();
    leave(w, &LESSER, dir, pk, &b).unwrap();
    h.server.try_save().unwrap();
    (pk, a, b)
}

/// Rule 9 — the shelf is in the save with the bodies only it names, and the maker's own right with it. No challenge
/// survives. Saving it again writes the same bytes.
#[test]
fn a_shelf_and_its_bodies_survive_a_restart() {
    let _g = WorldsRootGuard::new("library-shelf-restart");
    let dir = root("shelf-restart");
    let (pk, a, _) = saved_library(&dir);
    let field = saved("w").library_shelves.expect("written");
    let mut h = reopen("w");
    assert_eq!(names(&h.server.world, &LESSER).len(), 2);
    let copy = shelf::copy_source(&mut h.server.world, &LESSER, &design_hash(&a)).expect("with every plaque gone");
    assert_eq!((copy.cells.clone(), copy.mark), (a.cells.clone(), a.mark));
    h.server.try_save().unwrap();
    assert_eq!(saved("w").library_shelves.as_ref(), Some(&field), "the same bytes");
    let w = &mut h.server.world;
    let p = proof::ask_to_take_down(w, AT, &design_hash(&a), pk).unwrap();
    let sig = proof::sign(&dir, Owner::Persona(pk), &p).unwrap();
    drop(h);
    let mut h = reopen("w");
    assert_eq!(proof::take_down(&mut h.server.world, pk, &p.nonce, &sig).err(), Some(ShelfRefusal::Stale), "a restart forgets what it asked");
    shelf::take_down(&mut h.server.world, AT, &design_hash(&a), Remover::Persona(pk)).expect("still the maker's");
    h.server.try_save().unwrap();
    assert_eq!(saved("w").plan_keep.unwrap().bodies.len(), 1, "taken down, its body left the save too");
}

/// A save refused after the maker's answer, or a machine that stopped before it, leaves nothing on the shelf, and
/// nobody else gains by it: the maker does it again with a new challenge and there is one drawing.
#[test]
fn a_save_that_fails_leaves_nothing_on_the_shelf() {
    let _g = WorldsRootGuard::new("library-shelf-failed-save");
    let dir = root("shelf-failed");
    let (pk, other) = (persona(), persona());
    let me = Owner::Persona(pk);
    let mut h = fresh("w");
    let plan = capture(&mut h.server.world, 0, block::STONE, &dir, me);
    h.server.try_save().unwrap();
    let before = std::fs::read(crate::save::world_dir("w").join("world.dat")).unwrap();

    let p = ask(&mut h.server.world, &plan, pk);
    let sig = proof::sign(&dir, me, &p).unwrap();
    let left = proof::leave(&mut h.server.world, &ecs(), &LESSER, &plan, pk, &p.nonce, &sig).unwrap();
    crate::save_format::with_world_dat_cap(before.len() / 2, || h.server.try_save().expect_err("refused"));
    shelf::withdraw(&mut h.server.world, left);
    assert!(names(&h.server.world, &LESSER).is_empty());
    assert_eq!(std::fs::read(crate::save::world_dir("w").join("world.dat")).unwrap(), before);

    // Stopped between the answer and the save.
    let left = leave_as_local_seat(&mut h.server.world, &ecs(), &LESSER, &dir, me, &plan).unwrap();
    drop((left, h));
    let mut h = reopen("w");
    let w = &mut h.server.world;
    assert!(names(w, &LESSER).is_empty() && w.plan_keep.is_empty());
    for who in [other, pk] {
        assert_eq!(proof::leave(w, &ecs(), &LESSER, &plan, who, &p.nonce, &sig).err(), Some(ShelfRefusal::Stale));
    }
    assert_eq!(leave(w, &LESSER, &dir, other, &plan), Err(ShelfRefusal::NotYours));
    leave(w, &LESSER, &dir, pk, &plan).unwrap();
    assert_eq!(leave(w, &LESSER, &dir, pk, &plan), Err(ShelfRefusal::AlreadyHere), "one original");
    h.server.try_save().unwrap();
    assert_eq!(names(&reopen("w").server.world, &LESSER).len(), 1);
}

/// One shelf as the field writes it.
type Row = (ShelfAt, Vec<shelf::Drawing>);

fn rows(field: &Option<SavedTable>) -> Vec<Row> {
    bincode::deserialize(&field.as_ref().expect("a shelf").rows).unwrap()
}

fn field(rows: &[Row]) -> Option<SavedTable> {
    Some(SavedTable { rows: bincode::serialize(rows).unwrap() })
}

/// Damaged or hand-made input: a field that cannot be read or is past its cap goes whole and takes the bodies only
/// it named; a drawing whose body is missing, spoiled or another design goes alone.
#[test]
fn a_damaged_shelf_keeps_what_still_stands_up() {
    let _g = WorldsRootGuard::new("library-shelf-damage");
    let dir = root("shelf-damage");
    let (_, a, b) = saved_library(&dir);
    let good = saved("w");
    let open = |s: &crate::save::WorldSave| {
        write_saved("w", s);
        let h = reopen("w");
        (names(&h.server.world, &LESSER), h.server.world.plan_keep.bodies().count())
    };
    let cap = crate::works::library_shelf::save::MAX_SHELVES_BYTES as usize;
    let mut trailing = good.library_shelves.clone().unwrap();
    trailing.rows.push(0);
    for bad in [SavedTable { rows: vec![0xFF; 40] }, SavedTable { rows: vec![0; cap + 1] }, trailing] {
        let mut s = saved_as(&good);
        s.library_shelves = Some(bad);
        assert_eq!(open(&s), (Vec::new(), 0));
    }
    let only_b = vec![name_of(&design_hash(&b))];
    let at_a = |r: &[Row]| r[0].1.iter().position(|d| d.design == design_hash(&a)).unwrap();
    for (what, spoil) in [
        ("another design's hash", (|d: &mut shelf::Drawing| d.design = [0; 32]) as fn(&mut shelf::Drawing)),
        ("a body that is not there", |d| d.body = [7; 32]),
    ] {
        let mut s = saved_as(&good);
        let mut r = rows(&s.library_shelves);
        let i = at_a(&r);
        spoil(&mut r[0].1[i]);
        s.library_shelves = field(&r);
        assert_eq!(open(&s), (only_b.clone(), 1), "{what}");
    }
    let mut s = saved_as(&good);
    let marker = crate::plan::marker(&washed(&a));
    s.plan_keep.as_mut().unwrap().bodies.iter_mut().find(|k| k.marker == marker).unwrap().body = vec![1, 2, 3];
    assert_eq!(open(&s), (only_b, 1), "a spoiled body");
    // A design twice, and more parents than a mark carries: one drawing, the newest 32 parents.
    let mut r = rows(&good.library_shelves);
    r[0].1[0].parents = (0..40).map(|i| [i; 32]).collect();
    let twice = r[0].1[0].clone();
    r[0].1.push(twice);
    let mut s = saved_as(&good);
    s.library_shelves = field(&r);
    assert_eq!(open(&s).0.len(), 2);
    let h = reopen("w");
    h.server.try_save().unwrap();
    let back = rows(&saved("w").library_shelves);
    assert_eq!((back[0].1.len(), back[0].1[0].parents.len(), back[0].1[0].parents[0]), (2, 32, [8; 32]));
}

/// `s`, read again from its own bytes (a `WorldSave` is not `Clone`).
fn saved_as(s: &crate::save::WorldSave) -> crate::save::WorldSave {
    bincode::deserialize(&bincode::serialize(s).unwrap()).unwrap()
}

/// Rule 9 — an export, a fork and a hand-made file that arrives keep the drawings and hold no maker's key or mark on
/// the shelf, so only the new owner can take one down. The owner's own archive keeps them.
#[test]
fn a_copy_of_the_world_keeps_the_drawings_and_no_maker() {
    let _g = WorldsRootGuard::new("library-shelf-export");
    let dir = root("shelf-export");
    let (pk, a, _) = saved_library(&dir);
    let own = saved("w");
    assert!(holds_bytes(&own.library_shelves.as_ref().unwrap().rows, &pk), "the positive control");
    let clean = |s: &crate::save::WorldSave, what: &str| {
        let r = rows(&s.library_shelves);
        assert_eq!(r[0].1.len(), 2, "{what}: the drawings");
        assert!(r[0].1.iter().all(|d| d.mark.is_none() && d.maker.is_none()), "{what}: nobody");
        assert!(!holds_bytes(&bincode::serialize(s).unwrap(), &pk), "{what}: no key anywhere");
        assert_eq!(s.plan_keep.as_ref().unwrap().bodies.len(), 2, "{what}: the bodies");
    };
    let meta = WorldMeta::new("w");
    let exported = crate::world_archive::pack_world_for_export(&meta, saved("w"), &World::new(), &[]).unwrap();
    clean(&crate::world_archive::unpack_world(&exported, &mut World::new()).unwrap().1, "an export");
    let hand_made = crate::world_archive::pack_world(&meta, &own, &World::new(), &[]).unwrap();
    let kept = crate::world_archive::unpack_world(&hand_made, &mut World::new()).unwrap().1;
    assert_eq!(kept.library_shelves, own.library_shelves, "the owner's own archive");
    let arrived = crate::world_archive::unpack_world_for_import(&hand_made, &mut World::new()).unwrap().1;
    clean(&arrived, "an import");
    crate::save::save_world_meta("w", &meta).unwrap();
    let fork = crate::save::fork_world("w", "W").unwrap();
    clean(&saved(&fork), "a fork");
    assert_eq!(saved("w").library_shelves, own.library_shelves, "the source is untouched");

    write_saved("w", &arrived);
    let mut h = reopen("w");
    let w = &mut h.server.world;
    let design = design_hash(&a);
    assert!(!shelf::list(w, &LESSER, Some(&pk)).unwrap().iter().any(|l| l.yours));
    assert!(shelf::copy_source(w, &LESSER, &design).unwrap().may_be_parent());
    assert_eq!(shelf::take_down(w, AT, &design, Remover::Persona(pk)).err(), Some(ShelfRefusal::NotAllowed));
    assert_eq!(proof::ask_to_take_down(w, AT, &design, pk).err(), Some(ShelfRefusal::NotAllowed));
    shelf::take_down(w, AT, &design, Remover::Owner).expect("the owner");
}

/// A sleeping world lists nothing and writes the field back as it came; a joined client's world holds none.
#[test]
fn a_sleeping_world_carries_its_shelves() {
    let _g = WorldsRootGuard::new("library-shelf-asleep");
    let dir = root("shelf-asleep");
    let _ = saved_library(&dir);
    let before = saved("w").library_shelves;
    let h = open_as("w", KeepRole::Asleep);
    assert_eq!(shelf::list(&h.server.world, &LESSER, None), Err(ShelfRefusal::NotKeptHere));
    h.server.try_save().unwrap();
    assert_eq!(saved("w").library_shelves, before, "byte for byte");
    let off = open_as("w", KeepRole::Off);
    assert_eq!(shelf::save::capture(&off.server.world), None);
    assert_eq!(shelf::list(&off.server.world, &LESSER, None), Err(ShelfRefusal::NotKeptHere));
}

/// The live digest covers the shelves, so a checkpoint taken after a drawing is left is a different one.
#[test]
fn the_live_digest_covers_the_shelves() {
    let dir = root("shelf-digest");
    let pk = persona();
    let mut s = crate::server::GameServer::new(0, "digest".into(), 42);
    let plan = capture(&mut s.world, 0, block::STONE, &dir, Owner::Persona(pk));
    plan_keep::install_built(&mut s.world, (0, 90, 0), &plan);
    let before = s.sim_digest();
    leave(&mut s.world, &LESSER, &dir, pk, &plan).unwrap();
    assert_ne!(before, s.sim_digest());
}
