//! Tier 3 S11 step H3b-2 (decisions 9, 10) — the Plan file actions, checked when they happen, through the real
//! code: the picker's request (`plan_file_action::{open_request, save_request}`), its worker's commit and read
//! (`native_file_dialog::{commit_plan, read_plan}`, the gate under a real household's writers' lock), the
//! opened file reaching the game (`open_bytes`: admission and the Drafting Table's tail) and the folio draw, on
//! a temporary data root with real files. No OS dialog is opened.
use super::folio::{contains, folio_bytes, named_capture, seat};
use super::plan_copy::{paper, paper_held, plans, window};
use super::plan_tables::{checked_row, commit, lay, root};
use crate::admin::test_rig::Rig;
use crate::admin::Body;
use crate::block;
use crate::capability::Limit;
use crate::folio;
use crate::inventory::Inventory;
use crate::join_rules::NO_PLANS_OUT;
use crate::native_file_dialog::{commit_plan, read_plan, FileDialogResult};
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_copy::Seat;
use crate::plan_file::{self, link_hash};
use crate::plan_file_action::{
    gate, open_bytes, open_picked, open_request, save_request, Ask, Here, Way, LEFT_THAT_WORLD, NOT_AT_THE_TABLE, NO_PLANS_IN,
    SOMEONE_ELSE_NOW,
};
use crate::plan_file_game::watch;
use crate::plan_wash::{design_hash, name_of};
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::save::WorldsRootGuard;
use crate::world::World;
use nostr::Keys;

/// A household with an admin, a child persona (seat 0, signed in) and a sibling persona.
struct Rigged {
    rig: Rig,
    admin: Keys,
    child: nostr::PublicKey,
    sibling: nostr::PublicKey,
    /// S11b G3b (F1) — this thread sees sign-in generation [`SIGN_IN`] (the real one is every thread's).
    _sign_in: crate::persona_bound::SignInGuard,
}

/// The sign-in generation the child is signed in under in these tests.
const SIGN_IN: u64 = 41;

impl Rigged {
    fn new(tag: &str) -> Rigged {
        let mut rig = Rig::new(tag);
        let admin = Keys::generate();
        rig.claim(&admin).unwrap();
        let _sign_in = crate::persona_bound::sign_in_as(SIGN_IN);
        Rigged { rig, admin, child: Keys::generate().public_key(), sibling: Keys::generate().public_key(), _sign_in }
    }

    /// The child's own limits now `off` (replacing the last such record).
    fn limit(&mut self, off: &[Limit]) {
        let off = off.iter().copied().collect();
        self.rig.add(&self.admin, Body::Limits { subject: Some(self.child), off, guests: None }).unwrap();
    }

    fn me(&self) -> Owner {
        Owner::Persona(self.child.to_bytes())
    }

    fn here(&self) -> Here {
        Here { visit: 7, live: true, signed_in: Some(self.child), sign_in: SIGN_IN }
    }
}

fn survival(s: &mut PlayerSlot) -> Seat<'_> {
    Seat { slot: s, index: 0, mode: PlayMode::Survival, web: false }
}

/// The file bytes of `plan`, held in `w`, written at `dir/<name>`.
fn file_of(plan: &PlanData, w: &World, dir: &std::path::Path, name: &str) -> (std::path::PathBuf, Vec<u8>) {
    let bytes = plan_file::encode(plan, &w.plan_tables).expect("a sound Plan");
    let path = dir.join(name);
    plan_file::write_file(&path, &bytes).unwrap();
    (path, bytes)
}

/// A Drafting Table two blocks ahead of `s`'s eye in `w`: the table the seat's window is open on.
fn table_by(w: &mut World, s: &PlayerSlot) -> Option<(i32, i32, i32)> {
    let eye = s.player.eye_pos();
    let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
    w.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
    Some(cell)
}

/// An opened file's bytes reaching the game under `here`, at `table`, refused with `want`: nothing in the
/// seat's window, the world's tables or the folio changed.
#[allow(clippy::too_many_arguments)]
fn open_refused(
    w: &mut World,
    s: &mut PlayerSlot,
    table: Option<(i32, i32, i32)>,
    bytes: &[u8],
    ask: &Ask,
    here: &Here,
    h: &mut Rigged,
    dir: &std::path::Path,
    want: &str,
) {
    let pk = h.child.to_bytes();
    let (before, marks, makers, folio) = (window(s), w.plan_tables.marks.clone(), w.plan_tables.makers.clone(), folio_bytes(dir, &pk));
    let me = h.me();
    let got = open_bytes(w, survival(s), table, Ok(bytes.to_vec()), ask, here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), dir, me);
    assert_eq!(got.map(|_| ()), Err(want), "{here:?}");
    assert_eq!(window(s), before, "{want}: nothing taken, nothing added");
    assert_eq!((&w.plan_tables.marks, &w.plan_tables.makers), (&marks, &makers), "{want}: no row");
    assert_eq!(folio_bytes(dir, &pk), folio, "{want}: no folio entry");
}

/// Decision 10 — a denied file action and a stale picker result change nothing. The picker opens while "Bring
/// Plans in" allows it; the grown-up turns it off while the dialog is open: the worker asks again immediately
/// before its read and reads nothing (the gate never runs its I/O). Bytes already read that reach the game
/// after the limit went off, after a world change (a new visit, or back in the lobby) or after the seat became
/// another persona (or signed out) are refused there: no paper, no Plan, no row, no folio entry. A worker whose
/// world moved on refuses too. Control: allowed, the file is opened at the table for one paper.
#[test]
fn a_denied_file_action_and_a_stale_picker_result_change_nothing() {
    let _worlds = WorldsRootGuard::new("pfa-denied");
    let dir = root("pfa-denied");
    let mut h = Rigged::new("h3b2-denied");
    // S11b (S11-06): the worker also asks who is signed in now; the child is, on this thread.
    let _live = crate::save::signed_in_as(Some(&h.child.to_hex()));
    let me = h.me();
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let (path, bytes) = file_of(&plan, &a, &dir, "barn.axeplan");
    let here = h.here();
    let seen = watch(here);
    let ask = here.ask(0, Way::In);
    assert_eq!(ask, Ask { seat: 0, visit: 7, persona: Some(h.child), sign_in: SIGN_IN, way: Way::In }, "the request carries seat, world and persona");

    // The picker opens while allowed; the limit goes off while the dialog is open.
    let opened = open_request(ask, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone()).expect("allowed at the press");
    h.limit(&[Limit::PlansIn]);
    assert!(matches!(read_plan(&path, opened), FileDialogResult::Refused(NO_PLANS_IN)), "the worker asks again before it reads");
    let mut ran = false;
    assert_eq!(gate(ask, seen.clone(), h.rig.paths.clone())(&mut || ran = true), Err(NO_PLANS_IN));
    assert!(!ran, "a refused gate runs no I/O");
    assert_eq!(open_request(ask, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone()).err(), Some(NO_PLANS_IN), "denied at the press");

    let mut b = World::new();
    let mut s = seat();
    let table = table_by(&mut b, &s);
    s.inventory.set_slot(0, Some(paper(2)));
    open_refused(&mut b, &mut s, table, &bytes, &ask, &here, &mut h, &dir, NO_PLANS_IN);
    h.limit(&[]);

    // Stale results: a new world visit, the lobby, another persona, signed out.
    for (now, want) in [
        (Here { visit: 8, ..here }, LEFT_THAT_WORLD),
        (Here { live: false, ..here }, LEFT_THAT_WORLD),
        (Here { signed_in: Some(h.sibling), ..here }, SOMEONE_ELSE_NOW),
        (Here { signed_in: None, ..here }, SOMEONE_ELSE_NOW),
        // S11b G3b (F1): the same persona signed out and in again (no frame published the sign-out).
        (Here { sign_in: SIGN_IN + 2, ..here }, SOMEONE_ELSE_NOW),
    ] {
        open_refused(&mut b, &mut s, table, &bytes, &ask, &now, &mut h, &dir, want);
        *seen.lock().unwrap() = now;
        assert!(matches!(read_plan(&path, gate(ask, seen.clone(), h.rig.paths.clone())), FileDialogResult::Refused(w) if w == want), "the worker: {want}");
    }

    // Control: allowed and current, the worker reads and the table opens it for one paper.
    *seen.lock().unwrap() = here;
    let FileDialogResult::PlanToOpen(read) = read_plan(&path, gate(ask, seen.clone(), h.rig.paths.clone())) else {
        panic!("control: the worker reads");
    };
    let held = open_bytes(&mut b, survival(&mut s), table, read, &ask, &here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), &dir, me).expect("opened");
    assert_eq!(paper_held(&s), 1, "one paper");
    assert_eq!(plans(&s), vec![held.clone()]);
    assert_eq!((held.name.clone(), design_hash(&held), held.mark), (name_of(&design_hash(&plan)), design_hash(&plan), plan.mark));
    let entries = folio::load(&dir, me).entries().to_vec();
    assert_eq!(entries.last(), Some(&folio::entry_for(&held, held.mark, &b.plan_tables)), "an opened file enters the folio");
}

/// Decision 10 — a stale export writes no file: "Save to file" is allowed when pressed, then, before the
/// worker's write, the world moves on, another persona signs in, or the grown-up turns "send Plans out" off:
/// the write is refused, an existing file at the destination is not overwritten, a new destination is not
/// created, and no temporary file is left. Control: the allowed write lands and reads back as the Plan.
#[test]
fn a_stale_export_writes_no_file() {
    let _worlds = WorldsRootGuard::new("pfa-stale-export");
    let dir = root("pfa-stale-export");
    let mut h = Rigged::new("h3b2-stale-export");
    // S11b (S11-06): the worker also asks who is signed in now; the child is, on this thread.
    let _live = crate::save::signed_in_as(Some(&h.child.to_hex()));
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, h.me());
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let old = out.join("old.axeplan");
    std::fs::write(&old, b"the old file").unwrap();
    let here = h.here();
    let ask = here.ask(0, Way::Out);
    let files = |out: &std::path::Path| std::fs::read_dir(out).unwrap().count();

    for (stale, want) in [
        (Some(Here { visit: 8, ..here }), LEFT_THAT_WORLD),
        (Some(Here { signed_in: Some(h.sibling), ..here }), SOMEONE_ELSE_NOW),
        // S11b G3b (F1): A, signed out, A again before the worker's write.
        (Some(Here { sign_in: SIGN_IN + 2, ..here }), SOMEONE_ELSE_NOW),
        (None, NO_PLANS_OUT),
    ] {
        let seen = watch(here);
        let (bytes, pressed) = save_request(&plan, &a, ask, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone()).expect("allowed at the press");
        match stale {
            Some(now) => *seen.lock().unwrap() = now,
            None => h.limit(&[Limit::PlansOut]),
        }
        assert!(matches!(commit_plan(&old, &bytes, pressed), FileDialogResult::Refused(w) if w == want), "{want}");
        assert_eq!(std::fs::read(&old).unwrap(), b"the old file", "{want}: not overwritten");
        let gate = gate(ask, seen.clone(), h.rig.paths.clone());
        let fresh = out.join("new.axeplan");
        assert!(matches!(commit_plan(&fresh, &bytes, gate), FileDialogResult::Refused(_)), "{want}: a new destination");
        assert!(!fresh.exists(), "{want}: not created");
        assert_eq!(files(&out), 1, "{want}: no temporary file left");
        h.limit(&[]);
    }

    // Control.
    let seen = watch(here);
    let (bytes, gate) = save_request(&plan, &a, ask, &here, h.rig.store.household(), seen, h.rig.paths.clone()).unwrap();
    assert!(matches!(commit_plan(&old, &bytes, gate), FileDialogResult::PlanSaved(_)));
    let back = plan_file::decode(&std::fs::read(&old).unwrap()).expect("a Plan file");
    assert_eq!(design_hash(&back.plan), design_hash(&plan));
}

/// Decision 10 — the two limits are independent: with "Bring Plans in" off, "Save to file" is allowed at the
/// press and at the commit and writes, while opening is refused; with "send Plans out" off instead, opening is
/// allowed (the worker reads) and saving is refused at the press and at the commit.
#[test]
fn an_export_is_allowed_when_imports_are_restricted() {
    let _worlds = WorldsRootGuard::new("pfa-independent");
    let dir = root("pfa-independent");
    let mut h = Rigged::new("h3b2-independent");
    // S11b (S11-06): the worker also asks who is signed in now; the child is, on this thread.
    let _live = crate::save::signed_in_as(Some(&h.child.to_hex()));
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, h.me());
    let (path, _) = file_of(&plan, &a, &dir, "in.axeplan");
    let here = h.here();
    let seen = watch(here);
    let (ask_in, ask_out) = (here.ask(0, Way::In), here.ask(0, Way::Out));
    let target = dir.join("out.axeplan");

    h.limit(&[Limit::PlansIn]);
    let (bytes, gate_out) = save_request(&plan, &a, ask_out, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone())
        .expect("an export is allowed when imports are restricted");
    assert!(matches!(commit_plan(&target, &bytes, gate_out), FileDialogResult::PlanSaved(_)), "and written");
    assert!(target.exists());
    assert_eq!(open_request(ask_in, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone()).err(), Some(NO_PLANS_IN));
    assert!(matches!(read_plan(&path, gate(ask_in, seen.clone(), h.rig.paths.clone())), FileDialogResult::Refused(NO_PLANS_IN)));

    h.limit(&[Limit::PlansOut]);
    let gate_in = open_request(ask_in, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone()).expect("an import is allowed when exports are restricted");
    assert!(matches!(read_plan(&path, gate_in), FileDialogResult::PlanToOpen(Ok(_))), "and read");
    let refused = save_request(&plan, &a, ask_out, &here, h.rig.store.household(), seen.clone(), h.rig.paths.clone());
    assert_eq!(refused.err(), Some(NO_PLANS_OUT));
    std::fs::remove_file(&target).unwrap();
    assert!(matches!(commit_plan(&target, &bytes, gate(ask_out, seen, h.rig.paths.clone())), FileDialogResult::Refused(NO_PLANS_OUT)));
    assert!(!target.exists());
}

/// Plan tests list — a derivative carries its parent's marks through a file and the folio: a derivative made in
/// one world (Save As appends the parent's (design hash, mark)) is saved to a file and opened at a table in a
/// second world, which keeps the parent's mark with the derivative's row and names the parent by its design;
/// the folio entry the open wrote carries the same ancestry, and a draw of it in a third world does too.
#[test]
fn a_derivative_carries_its_parents_marks_through_file_and_folio() {
    let _worlds = WorldsRootGuard::new("pfa-derivative");
    let dir = root("pfa-derivative");
    let mut h = Rigged::new("h3b2-derivative");
    let me = h.me();
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let mut pending = lay(&mut a, 10, 3, block::OAK_PLANKS);
    pending.candidate.data.name = "Barn Annexe".into();
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut Inventory::new_client(), pending, Some(&parent), &dir, me).committed_plan;
    crate::plan_store::remember(&child);
    let (d_parent, d_child) = (design_hash(&parent), design_hash(&child));
    let parent_mark = checked_row(&a, &parent).mark(parent.mark.unwrap());
    let lineage = vec![Some((d_parent, parent_mark))];
    assert_eq!(checked_row(&a, &child).ancestors, lineage, "Save As carried the parent's mark");
    // S11b, S11-16 (ruling R2) — the plaque shows the verified parent's two words, never its key.
    let after = vec![format!("After a design by {}", crate::plan_mark::two_words(&parent.mark.unwrap()))];
    let after_lines = |w: &World, d: &crate::plan_tables::DesignHash, m| crate::plan_claim::after_design_lines(&w.plan_tables, Some(d), m);
    assert_eq!(after_lines(&a, &d_child, child.mark), after, "the derivative's plaque names its parent's mark");
    assert!(!after[0].contains(&hex::encode(parent.mark.unwrap().0)), "two words, never hex");

    // The file, opened at a table in world b.
    let (_, bytes) = file_of(&child, &a, &dir, "annexe.axeplan");
    let here = h.here();
    let ask = here.ask(0, Way::In);
    let mut b = World::new();
    let mut s = seat();
    let table = table_by(&mut b, &s);
    s.inventory.set_slot(0, Some(paper(4)));
    let in_b = open_bytes(&mut b, survival(&mut s), table, Ok(bytes), &ask, &here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), &dir, me).expect("opened");
    assert_eq!((design_hash(&in_b), in_b.mark), (d_child, child.mark));
    assert_eq!(checked_row(&b, &in_b).ancestors, lineage, "the parent's mark arrived with the file");
    assert!(crate::plan_mark::verify_mark(&parent_mark, &d_parent), "and verifies against the parent's design");
    assert_eq!(in_b.derivation_chain[0].plan_hash, link_hash(&d_parent), "the parent named by its design");
    assert_eq!(after_lines(&b, &d_child, in_b.mark), after, "and so does one opened from the file");

    // The folio entry the open wrote, drawn in world c.
    let entry = folio::load(&dir, me).entries().iter().rev().find(|e| e.design_hash == d_child).cloned().expect("the entry");
    assert_eq!((entry.mark.map(|m| m.key), entry.ancestors.clone()), (child.mark, lineage.clone()), "the folio keeps the ancestry");
    let mut c = World::new();
    let in_c = crate::drafting::draw_from_folio(&mut c, survival(&mut s), &entry, &crate::plans_from_outside::Outside::open(), &dir, me).expect("drawn");
    assert_eq!((design_hash(&in_c), in_c.mark), (d_child, child.mark));
    assert_eq!(checked_row(&c, &in_c).ancestors, lineage, "the parent's mark arrived with the draw");
    assert_eq!(in_c.derivation_chain[0].plan_hash, link_hash(&d_parent));
    assert_eq!(after_lines(&c, &d_child, in_c.mark), after, "and one drawn from the folio");
    assert_eq!(paper_held(&s), 2, "one paper each");
}

/// S11b, S11-16 (ruling R2) — only a verified ancestor mark is named: an ancestor whose signature does not check
/// out against the design it carries, or a row whose own mark does not, shows no "After a design by" line.
#[test]
fn an_ancestor_mark_that_does_not_verify_shows_no_after_a_design_by_line() {
    let _worlds = WorldsRootGuard::new("pfa-after-unverified");
    let dir = root("pfa-after-unverified");
    let h = Rigged::new("s11b-after-unverified");
    let me = h.me();
    let mut a = World::new();
    let parent = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let mut pending = lay(&mut a, 10, 3, block::OAK_PLANKS);
    pending.mark_as_derivative = true;
    let child = commit(&mut a, &mut Inventory::new_client(), pending, Some(&parent), &dir, me).committed_plan;
    let (d_child, key) = (design_hash(&child), child.mark.unwrap());
    let lines = |w: &World| crate::plan_claim::after_design_lines(&w.plan_tables, Some(&d_child), Some(key));
    assert_eq!(lines(&a).len(), 1, "the verified parent is named");
    let good = a.plan_tables.marks.get(&key).unwrap().clone();
    let mut row = good.clone();
    if let Some(Some((_, m))) = row.ancestors.first_mut() {
        m.sig[0] ^= 1;
    }
    a.plan_tables.marks.insert(key, row);
    assert_eq!(lines(&a), Vec::<String>::new(), "an ancestor signature that fails names nobody");
    let mut row = good.clone();
    row.sig[0] ^= 1;
    a.plan_tables.marks.insert(key, row);
    assert_eq!(lines(&a), Vec::<String>::new(), "nor does a row whose own mark fails");
    a.plan_tables.marks.insert(key, good);
    assert_eq!(crate::plan_claim::after_design_lines(&a.plan_tables, Some(&[9; 32]), Some(key)), Vec::<String>::new(), "nor a row for another design");
}

/// Decision 10, B §3.5 — naming a copy, then saving it to a file and drawing it: the typed name lives in this
/// world only. The file carries neither the typed name nor the original's; opened elsewhere the Plan shows its
/// generated name, the folio holds no typed name, and a draw of it shows the generated name too. The design and
/// the mark survive.
#[test]
fn naming_a_copy_then_exporting_and_drawing_it() {
    let _worlds = WorldsRootGuard::new("pfa-naming");
    let dir = root("pfa-naming");
    let mut h = Rigged::new("h3b2-naming");
    let me = h.me();
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let mut copy = plan.clone();
    assert!(crate::plan_claim::name_copy(&mut copy, "Secret Den"));
    crate::plan_store::remember(&copy);
    assert_eq!((copy.name.as_str(), design_hash(&copy), copy.mark), ("Secret Den", design_hash(&plan), plan.mark));
    let generated = name_of(&design_hash(&plan));

    let (_, bytes) = file_of(&copy, &a, &dir, "den.axeplan");
    for typed in [&b"Secret Den"[..], b"Barn"] {
        assert!(!contains(&bytes, typed), "the file carries no typed name");
    }
    let here = h.here();
    let mut b = World::new();
    let mut s = seat();
    let table = table_by(&mut b, &s);
    s.inventory.set_slot(0, Some(paper(4)));
    let in_b = open_bytes(&mut b, survival(&mut s), table, Ok(bytes), &here.ask(0, Way::In), &here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), &dir, me).expect("opened");
    assert_eq!((in_b.name.as_str(), design_hash(&in_b), in_b.mark), (generated.as_str(), design_hash(&plan), plan.mark));

    let folio_file = folio_bytes(&dir, &h.child.to_bytes());
    assert!(!contains(&folio_file, b"Secret Den"), "no typed name in the folio");
    let entry = folio::load(&dir, me).entries().last().cloned().expect("the open's entry");
    let mut c = World::new();
    let in_c = crate::drafting::draw_from_folio(&mut c, survival(&mut s), &entry, &crate::plans_from_outside::Outside::open(), &dir, me).expect("drawn");
    assert_eq!(in_c.name, generated, "drawn by its generated name");
    assert!(!format!("{in_c:?}").contains("Secret Den"));
}

/// Review m2 — an opened Plan file reaching the game is held only while its seat is at the Drafting Table its
/// window is open on, by the rule that closes the window (`drafting::table_at_hand`), asked before payment: with
/// no window open, walked out of reach, the table gone or the seat dead, it is refused with nothing paid, held,
/// recorded or entered in the folio. Control: back at the table, the same bytes open for one paper.
#[test]
fn an_opened_plan_file_with_no_table_at_hand_costs_nothing() {
    let _worlds = WorldsRootGuard::new("pfa-reach");
    let dir = root("pfa-reach");
    let mut h = Rigged::new("s11-fix-reach");
    let me = h.me();
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let (_, bytes) = file_of(&plan, &a, &dir, "barn.axeplan");
    let here = h.here();
    let ask = here.ask(0, Way::In);
    let mut b = World::new();
    let mut s = seat();
    let cell = table_by(&mut b, &s).expect("a table");
    s.inventory.set_slot(0, Some(paper(2)));
    let home = s.player.pos;

    open_refused(&mut b, &mut s, None, &bytes, &ask, &here, &mut h, &dir, NOT_AT_THE_TABLE);
    s.player.pos = home + glam::Vec3::new(0.0, 0.0, 12.0);
    open_refused(&mut b, &mut s, Some(cell), &bytes, &ask, &here, &mut h, &dir, NOT_AT_THE_TABLE);
    s.player.pos = home;
    b.set_block(cell.0, cell.1, cell.2, block::AIR);
    open_refused(&mut b, &mut s, Some(cell), &bytes, &ask, &here, &mut h, &dir, NOT_AT_THE_TABLE);
    b.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
    s.combat.dead = true;
    open_refused(&mut b, &mut s, Some(cell), &bytes, &ask, &here, &mut h, &dir, NOT_AT_THE_TABLE);
    s.combat.dead = false;

    let held = open_bytes(&mut b, survival(&mut s), Some(cell), Ok(bytes), &ask, &here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), &dir, me)
        .expect("control: at the table");
    assert_eq!(paper_held(&s), 1, "one paper");
    assert_eq!(plans(&s), vec![held]);
}

/// Review m5 — saving a Latent Plan to a file and opening it does not skip developing: the file keeps the
/// develop state (it is not text), so the Plan opened at a table is Latent with the exposure it had; a
/// developed Plan's file opens developed. The design and the mark are the same either way.
#[test]
fn a_latent_plans_file_opens_latent() {
    use crate::plan::DevelopState;
    let _worlds = WorldsRootGuard::new("pfa-latent");
    let dir = root("pfa-latent");
    let mut h = Rigged::new("s11-fix-latent");
    let me = h.me();
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let here = h.here();
    for (state, name) in [(DevelopState::Latent { exposure_ticks: 3 }, "latent.axeplan"), (DevelopState::Developed, "developed.axeplan")] {
        let mut held_here = plan.clone();
        held_here.develop_state = state;
        let (_, bytes) = file_of(&held_here, &a, &dir, name);
        assert_eq!(plan_file::decode(&bytes).unwrap().plan.develop_state, state, "{state:?}: the file keeps it");
        let mut b = World::new();
        let mut s = seat();
        let table = table_by(&mut b, &s);
        s.inventory.set_slot(0, Some(paper(2)));
        let held = open_bytes(&mut b, survival(&mut s), table, Ok(bytes), &here.ask(0, Way::In), &here, h.rig.store.household(), &crate::plans_from_outside::Outside::open(), &dir, me)
            .expect("opened");
        assert_eq!(held.develop_state, state, "{state:?}: the Plan opened is as it was saved");
        assert_eq!((design_hash(&held), held.mark), (design_hash(&plan), plan.mark));
        assert_eq!(plans(&s), vec![held]);
    }
}

/// Review m6 — `plans_from_outside` governs Plans coming in, never a Plan going out: with the policy at
/// `Host` and the Plan's mark refused here, the same Plan opened by seat 1 (signed out; the machine limits
/// allow it) is refused, while seat 1's "Save to file" is allowed at the press and its worker writes the file.
#[test]
fn export_is_never_gated_by_plans_from_outside() {
    use crate::plans_from_outside::{Outside, PlansFromOutside, NOT_FROM_YOU};
    let _worlds = WorldsRootGuard::new("pfa-export-outside");
    let dir = root("pfa-export-outside");
    let mut h = Rigged::new("s11-fix-export-outside");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, h.me());
    let key = plan.mark.expect("a signed-in capture is marked");
    let refused = crate::refused_marks::Refused::parse(&format!("{}\n", hex::encode(key.0)));
    let strict = Outside { policy: PlansFromOutside::Host, refused };
    let here = h.here();
    let seen = watch(here);

    // Coming in, seat 1 is refused by the policy (and the mark is refused here too).
    let (_, bytes) = file_of(&plan, &a, &dir, "in.axeplan");
    let mut b = World::new();
    let mut s = PlayerSlot::new(1, glam::Vec3::ZERO, 1.0);
    let table = table_by(&mut b, &s);
    s.inventory.set_slot(0, Some(paper(2)));
    let ask_in = here.ask(1, Way::In);
    assert_eq!(ask_in.persona, None, "seat 1 plays as no persona");
    let seat_1 = Seat { slot: &mut s, index: 1, mode: PlayMode::Survival, web: false };
    let got = open_bytes(&mut b, seat_1, table, Ok(bytes), &ask_in, &here, h.rig.store.household(), &strict, &dir, Owner::SignedOut);
    assert_eq!(got.map(|_| ()), Err(NOT_FROM_YOU), "coming in, the policy applies");
    assert_eq!(paper_held(&s), 2, "nothing paid");

    // Going out, the same seat and the same Plan: allowed at the press, written by the worker.
    let ask_out = here.ask(1, Way::Out);
    let target = dir.join("out.axeplan");
    let (out, gate_out) = save_request(&plan, &a, ask_out, &here, h.rig.store.household(), seen, h.rig.paths.clone())
        .expect("an export is never gated by plans_from_outside");
    assert!(matches!(commit_plan(&target, &out, gate_out), FileDialogResult::PlanSaved(_)), "and written");
    assert_eq!(std::fs::read(&target).unwrap(), out);
}

/// S11b (S11-06) — the worker asks who is signed in now, not the game's last publish: the watch still says the
/// child (the frame published it), but since then the child signed out, or the sibling signed in. The write
/// is refused (no file created) and the read reads nothing. Control: still the child, the file is written.
#[test]
fn a_sign_out_after_the_frame_publish_stops_the_write() {
    let _worlds = WorldsRootGuard::new("pfa-live-persona");
    let dir = root("pfa-live-persona");
    let mut h = Rigged::new("s11b-live-persona");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, h.me());
    let (path, _) = file_of(&plan, &a, &dir, "in.axeplan");
    let here = h.here();
    let (ask_out, ask_in) = (here.ask(0, Way::Out), here.ask(0, Way::In));
    let (child, sibling) = (h.child.to_hex(), h.sibling.to_hex());
    let target = dir.join("out.axeplan");
    let (bytes, _) = save_request(&plan, &a, ask_out, &here, h.rig.store.household(), watch(here), h.rig.paths.clone())
        .expect("allowed at the press");
    for now in [None, Some(sibling.as_str())] {
        let seen = watch(here);
        let _live = crate::save::signed_in_as(now);
        let wrote = commit_plan(&target, &bytes, gate(ask_out, seen.clone(), h.rig.paths.clone()));
        assert!(matches!(wrote, FileDialogResult::Refused(SOMEONE_ELSE_NOW)), "{now:?}: the write is refused");
        assert!(!target.exists(), "{now:?}: no file written");
        let read = read_plan(&path, gate(ask_in, seen, h.rig.paths.clone()));
        assert!(matches!(read, FileDialogResult::Refused(SOMEONE_ELSE_NOW)), "{now:?}: nothing read");
    }
    let _live = crate::save::signed_in_as(Some(&child));
    assert!(matches!(commit_plan(&target, &bytes, gate(ask_out, watch(here), h.rig.paths.clone())), FileDialogResult::PlanSaved(_)), "control");
    assert!(target.exists());
}

/// S11b (S11-07) — an opened file is kept for the persona it was checked for: the game checked it signed out
/// (the `Here` it read), and a sign-in published since says the child. The Plan is held as signed out, and the
/// child's folio gains nothing.
#[test]
fn an_opened_file_is_kept_for_the_persona_it_was_checked_for() {
    let _worlds = WorldsRootGuard::new("pfa-open-owner");
    let dir = root("pfa-open-owner");
    let mut h = Rigged::new("s11b-open-owner");
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Barn", &dir, h.me());
    let (_, bytes) = file_of(&plan, &a, &dir, "barn.axeplan");
    let here = Here { signed_in: None, ..h.here() };
    let ask = here.ask(0, Way::In);
    let mut b = World::new();
    let mut s = seat();
    let table = table_by(&mut b, &s);
    s.inventory.set_slot(0, Some(paper(2)));
    let pk = h.child.to_bytes();
    let before = folio_bytes(&dir, &pk);
    let _live = crate::save::signed_in_as(Some(&h.child.to_hex()));
    let outside = crate::plans_from_outside::Outside::open();
    let held = open_picked(&mut b, survival(&mut s), table, Ok(bytes), &ask, &here, h.rig.store.household(), &outside, &dir)
        .expect("opened as checked: signed out");
    assert_eq!(plans(&s), vec![held]);
    assert_eq!(folio_bytes(&dir, &pk), before, "the child's folio gains nothing");
}

/// S11b G1, S11-16 (ruling R2) — one "After a design by" line per verified ancestor mark, not per wording: two
/// distinct marks that happen to show the same two words are two lines.
#[test]
fn two_ancestor_marks_with_the_same_two_words_show_two_lines() {
    use crate::plan_mark::{fresh_secret, sign_mark, two_words};
    let first = fresh_secret().expect("a secret");
    let first_key = first.key().expect("a key");
    let twin = (0..10_000)
        .map(|_| fresh_secret().expect("a secret"))
        .find(|s| s.key().is_some_and(|k| k != first_key && two_words(&k) == two_words(&first_key)))
        .expect("another mark with the same two words");
    let (d_a, d_b, d_child) = ([1u8; 32], [2u8; 32], [3u8; 32]);
    let (a, b) = (sign_mark(&first, &d_a).unwrap(), sign_mark(&twin, &d_b).unwrap());
    let own = sign_mark(&fresh_secret().unwrap(), &d_child).unwrap();
    let mut tables = crate::plan_tables::PlanTables::default();
    tables.marks.insert(own.key, crate::plan_tables::MarkRow { design_hash: d_child, sig: own.sig, ancestors: vec![Some((d_a, a)), Some((d_b, b))] });
    let lines = crate::plan_claim::after_design_lines(&tables, Some(&d_child), Some(own.key));
    assert_eq!(lines, vec![format!("After a design by {}", two_words(&first_key)); 2], "one line per verified mark");
    // The same mark carried twice is still one line.
    tables.marks.get_mut(&own.key).unwrap().ancestors = vec![Some((d_a, a)), Some((d_a, a))];
    assert_eq!(crate::plan_claim::after_design_lines(&tables, Some(&d_child), Some(own.key)).len(), 1, "each mark once");
}

/// Tier 3 S14 (mutation follow-up) — the named file's gate asks the household's `NameTravels` for the persona
/// it was made for, under the writers' lock: with no grant it refuses and runs no I/O; with a standing grant for
/// that persona it runs; a grant for someone else does not count.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_named_gate_asks_name_travels_for_its_persona() {
    use crate::capability::Capability;
    use crate::plan_file_action::named_gate;
    let mut h = Rigged::new("s14-named-gate");
    let _live = crate::save::signed_in_as(Some(&h.child.to_hex()));
    let here = h.here();
    let seen = watch(here);
    let ask = here.ask(0, Way::Out);
    let grant = |who| Body::Grant { subject: Some(who), capability: Capability::NameTravels, scope: crate::capability::GrantScope::Standing, expires: None };

    let mut ran = false;
    assert_eq!(named_gate(ask, h.child, seen.clone(), h.rig.paths.clone())(&mut || ran = true), Err(crate::plan_name::NAMES_OFF));
    assert!(!ran, "no grant: the named write runs nothing");

    let sibling = h.sibling;
    h.rig.add(&h.admin, grant(sibling)).unwrap();
    let mut ran = false;
    assert_eq!(named_gate(ask, h.child, seen.clone(), h.rig.paths.clone())(&mut || ran = true), Err(crate::plan_name::NAMES_OFF));
    assert!(!ran, "a grant for someone else does not count");

    let mut ran = false;
    assert_eq!(gate(ask, seen.clone(), h.rig.paths.clone())(&mut || ran = true), Ok(()), "control: the plain gate does not ask");
    assert!(ran);

    let child = h.child;
    h.rig.add(&h.admin, grant(child)).unwrap();
    let mut ran = false;
    assert_eq!(named_gate(ask, h.child, seen, h.rig.paths.clone())(&mut || ran = true), Ok(()), "the child's own grant opens it");
    assert!(ran);
}
