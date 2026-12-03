//! Tier 3 S11 step H4 — `plans_from_outside` (decision 11) and the refused marks (decision 12; T6) at the
//! Drafting Table's actions, through the real routes: a folio draw (`drafting::draw_from_folio`), a Plan file
//! opened (`plan_file::encode`, `decode`, `admit`, then `drafting::hold_admitted`, as `open_bytes` runs it), and
//! the plaque rule (`refused_marks::Refused::refuses_plaque`, which `GameState::take_plaque_copy` asks before the
//! copy). Every folio is on a temporary data root; the Plan store is each test's own worlds root.

use super::folio::{draw_under, folio_bytes, named_capture, seat};
use super::plan_copy::{paper, plans, window, Window};
use super::plan_tables::{commit, lay, persona, root};
use crate::block;
use crate::comms::Tier;
use crate::drafting::{self, DrawRefusal};
use crate::folio::{self, FolioEntry};
use crate::inventory::Inventory;
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_copy::Seat;
use crate::plan_mark::{two_words, MarkKey};
use crate::plan_wash::design_hash;
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::plans_from_outside::{Outside, OutsideRefusal, PlansFromOutside, Who};
use crate::refused_marks::Refused;
use crate::save::WorldsRootGuard;
use crate::world::World;

fn outside(policy: PlansFromOutside, list: &str) -> Outside {
    Outside { policy, refused: Refused::parse(list) }
}

fn hex_of(key: &MarkKey) -> String {
    hex::encode(key.0)
}

/// What a refused action must leave as it was: the seat's window, the world's two tables, the folio file.
type Before = (Window, String, Vec<u8>);

fn tables(w: &World) -> String {
    format!("{:?}{:?}", w.plan_tables.marks, w.plan_tables.makers)
}

fn before(w: &World, s: &PlayerSlot, dir: &std::path::Path, pk: &[u8; 32]) -> Before {
    (window(s), tables(w), folio_bytes(dir, pk))
}

fn unchanged(w: &World, s: &PlayerSlot, dir: &std::path::Path, pk: &[u8; 32], was: &Before, why: &str) {
    assert_eq!(window(s), was.0, "{why}: nothing taken, nothing added");
    assert_eq!(tables(w), was.1, "{why}: no mark row, no maker row");
    assert_eq!(folio_bytes(dir, pk), was.2, "{why}: the folio is as it was");
}

/// A parent capture and its derivative in world `a`, both by `me`: the child's folio entry carries the parent's
/// (design hash, mark) as its one ancestor.
fn parent_and_child(a: &mut World, dir: &std::path::Path, me: Owner) -> (PlanData, PlanData, FolioEntry) {
    let parent = named_capture(a, 0, 2, "Old Mill", dir, me);
    let mut pending = lay(a, 10, 3, block::OAK_PLANKS);
    pending.candidate.data.name = "Old Mill Annexe".into();
    pending.mark_as_derivative = true;
    let child = commit(a, &mut Inventory::new_client(), pending, Some(&parent), dir, me).committed_plan;
    crate::plan_store::remember(&child);
    let entry = folio::load(dir, me).entries().iter().find(|e| e.design_hash == design_hash(&child)).expect("the child's entry").clone();
    assert_eq!(entry.ancestors.len(), 1, "the parent's mark rides the child's entry");
    (parent, child, entry)
}

/// Decision 11 — a folio draw obeys `plans_from_outside`: under `host` only the host's own seat (seat 0) draws
/// and another local seat is refused before any payment (nothing taken, no row, no folio change); under
/// `members` and `anyone` every local seat draws. `members` is the host's Kin and Kith plus local seats, never a
/// Ken contact or a stranger.
#[test]
fn a_folio_draw_obeys_plans_from_outside() {
    let _worlds = WorldsRootGuard::new("outside-draw");
    let dir = root("outside-draw");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    named_capture(&mut a, 0, 2, "Barn", &dir, me);
    let entry = folio::load(&dir, me).entries()[0].clone();

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(4)));
    let host_only = outside(PlansFromOutside::Host, "");
    let was = before(&b, &s, &dir, &pk);
    assert_eq!(
        draw_under(&mut b, &mut s, 1, PlayMode::Survival, &entry, &host_only, &dir, me).map(|_| ()),
        Err(DrawRefusal::Outside(OutsideRefusal::NotFromYou)),
        "seat 1 is not the host"
    );
    unchanged(&b, &s, &dir, &pk, &was, "host only, seat 1");
    assert!(draw_under(&mut b, &mut s, 0, PlayMode::Survival, &entry, &host_only, &dir, me).is_ok(), "the host draws");
    for policy in [PlansFromOutside::Members, PlansFromOutside::Anyone] {
        assert!(
            draw_under(&mut b, &mut s, 1, PlayMode::Survival, &entry, &outside(policy, ""), &dir, me).is_ok(),
            "{policy:?}: a local seat draws"
        );
    }
    assert_eq!(plans(&s).len(), 3, "three draws, three Plans");

    // Who `members` is (S6b's joiners ask the same rule).
    let joiner = |tier| Who { host: false, local_seat: false, contact: tier };
    let members = PlansFromOutside::Members;
    assert!(members.admits(joiner(Some(Tier::Kin))) && members.admits(joiner(Some(Tier::Kith))), "Kin and Kith");
    assert!(!members.admits(joiner(Some(Tier::Ken))), "a Ken contact is not a member");
    assert!(!members.admits(joiner(Some(Tier::Stranger))) && !members.admits(joiner(None)), "nor a stranger");
    assert!(!PlansFromOutside::Host.admits(joiner(Some(Tier::Kin))), "host only: not even Kin");
    assert!(PlansFromOutside::Anyone.admits(joiner(None)), "anyone");
}

/// Decisions 9, 12 — a folio draw of a refused mark costs nothing: refused by its two words or its hex, before
/// the paper, the store or the bag (nothing taken, no row, no folio change). With the line gone it draws.
#[test]
fn a_refused_folio_draw_costs_nothing() {
    let _worlds = WorldsRootGuard::new("refused-draw");
    let dir = root("refused-draw");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let plan = named_capture(&mut a, 0, 2, "Granary", &dir, me);
    let key = plan.mark.expect("marked");
    let entry = folio::load(&dir, me).entries()[0].clone();

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(1)));
    for list in [two_words(&key), hex_of(&key), format!("# the host's note\n{}", two_words(&key).to_uppercase())] {
        let was = before(&b, &s, &dir, &pk);
        let markers_before = crate::plan_store::resolve(entry.marker);
        assert_eq!(
            draw_under(&mut b, &mut s, 0, PlayMode::Survival, &entry, &outside(PlansFromOutside::Anyone, &list), &dir, me)
                .map(|_| ()),
            Err(DrawRefusal::Outside(OutsideRefusal::RefusedMark)),
            "{list:?}"
        );
        unchanged(&b, &s, &dir, &pk, &was, &list);
        assert_eq!(crate::plan_store::resolve(entry.marker), markers_before, "the store is as it was");
    }
    assert!(
        draw_under(&mut b, &mut s, 0, PlayMode::Survival, &entry, &outside(PlansFromOutside::Anyone, "# nothing\n"), &dir, me)
            .is_ok(),
        "with no line for it, it draws"
    );
    assert_eq!(plans(&s).len(), 1, "that one draws");
    assert!((0..36).all(|i| s.inventory.slot(i).is_none_or(|st| st.item != paper(1).item)), "and costs the paper");
}

/// Decision 12 — a descendant of a refused mark is refused in a world that never saw the parent: the
/// derivative's file (and its folio entry) carries the parent's (design hash, mark), and the parent's mark on
/// the list refuses it at the file open and the draw, before payment. Its own mark refuses it too; an unrelated
/// line does not.
#[test]
fn a_descendant_of_a_refused_mark_whose_parent_never_reached_this_world_is_refused() {
    let _worlds = WorldsRootGuard::new("refused-descendant");
    let dir = root("refused-descendant");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let (parent, child, entry) = parent_and_child(&mut a, &dir, me);
    let (pkey, ckey) = (parent.mark.expect("marked"), child.mark.expect("marked"));
    let bytes = crate::plan_file::encode(&child, &a.plan_tables).expect("a file");
    let unrelated = named_capture(&mut a, 20, 2, "Elsewhere", &dir, me).mark.expect("marked");

    let mut b = World::new();
    assert!(!b.plan_tables.marks.contains_key(&pkey), "the parent never reached world b");
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    let open = |b: &mut World, s: &mut PlayerSlot, gate: &Outside| {
        let admitted = crate::plan_file::admit(crate::plan_file::decode(&bytes).expect("decodes")).expect("admitted");
        let seat = Seat { slot: s, index: 0, mode: PlayMode::Survival, web: false };
        drafting::hold_admitted(b, seat, admitted, gate, &dir, me).map(|_| ())
    };
    for list in [hex_of(&pkey), two_words(&pkey), hex_of(&ckey)] {
        let gate = outside(PlansFromOutside::Anyone, &list);
        let was = before(&b, &s, &dir, &pk);
        assert_eq!(open(&mut b, &mut s, &gate), Err(DrawRefusal::Outside(OutsideRefusal::RefusedMark)), "file, {list}");
        unchanged(&b, &s, &dir, &pk, &was, "file");
        assert_eq!(
            draw_under(&mut b, &mut s, 0, PlayMode::Survival, &entry, &gate, &dir, me).map(|_| ()),
            Err(DrawRefusal::Outside(OutsideRefusal::RefusedMark)),
            "folio, {list}"
        );
        unchanged(&b, &s, &dir, &pk, &was, "folio");
    }
    // Only when the unrelated mark's words differ from the parent's and the child's is the line unrelated.
    if two_words(&unrelated) != two_words(&pkey) && two_words(&unrelated) != two_words(&ckey) {
        assert_eq!(open(&mut b, &mut s, &outside(PlansFromOutside::Anyone, &two_words(&unrelated))), Ok(()), "an unrelated line");
    }
    assert_eq!(open(&mut b, &mut s, &outside(PlansFromOutside::Anyone, &hex_of(&unrelated))), Ok(()), "an unrelated mark");
}

/// B §9 — a refused mark blocks its descendants at a plaque too: the plaque row's own mark key, and the ancestor
/// marks its `plan_marks` row carries, are what the copy action asks (`take_plaque_copy` asks this rule before
/// the copy); a plaque whose Plan carries no mark is never refused (T6).
#[test]
fn a_refused_mark_blocks_its_descendants() {
    let _worlds = WorldsRootGuard::new("refused-plaque");
    let dir = root("refused-plaque");
    let me = Owner::Persona(persona());
    let mut w = World::new();
    let (parent, child, _) = parent_and_child(&mut w, &dir, me);
    let (pkey, ckey) = (parent.mark.expect("marked"), child.mark.expect("marked"));
    let cell = (4, 70, 4);
    w.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&child));
    assert_eq!(w.architect_plaques[&cell].mark, Some(ckey), "the plaque carries the child's mark");
    assert!(Refused::parse(&hex_of(&pkey)).refuses_plaque(&w, cell), "the parent's mark refuses the child's plaque");
    assert!(Refused::parse(&hex_of(&ckey)).refuses_plaque(&w, cell), "its own mark");
    assert!(!Refused::parse("").refuses_plaque(&w, cell), "an empty list refuses nothing");
    w.architect_plaques.get_mut(&cell).unwrap().mark = None;
    assert!(!Refused::parse(&hex_of(&pkey)).refuses_plaque(&w, cell), "an unmarked Plan escapes (T6)");
}

/// S11b, S11-08 — the refusal is judged on the lineage the held Plan will carry: a world that already holds the
/// row for a mark (here the child's, whose row names its parent) binds a Plan of that mark and design to that
/// row, so a file of the child with its ancestry stripped is refused for the parent's mark, before payment, as
/// the plaque route (`refuses_plaque`, which reads the row) refuses it.
#[test]
fn a_stripped_file_of_a_known_refused_descendant_is_refused() {
    let _worlds = WorldsRootGuard::new("refused-stripped");
    let dir = root("refused-stripped");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let (parent, child, _) = parent_and_child(&mut a, &dir, me);
    let (pkey, ckey) = (parent.mark.expect("marked"), child.mark.expect("marked"));
    let bytes = crate::plan_file::encode(&child, &a.plan_tables).expect("a file");

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    let open = |b: &mut World, s: &mut PlayerSlot, gate: &Outside, strip: bool| {
        let mut incoming = crate::plan_file::decode(&bytes).expect("decodes");
        if strip {
            incoming.ancestors.clear();
        }
        let admitted = crate::plan_file::admit(incoming).expect("admitted");
        let seat = Seat { slot: s, index: 0, mode: PlayMode::Survival, web: false };
        drafting::hold_admitted(b, seat, admitted, gate, &dir, me).map(|_| ())
    };
    assert_eq!(open(&mut b, &mut s, &outside(PlansFromOutside::Anyone, ""), false), Ok(()), "the whole file first");
    let row = b.plan_tables.marks.get(&ckey).expect("world b holds the child's row");
    assert_eq!(row.ancestors.iter().flatten().map(|(_, m)| m.key).collect::<Vec<_>>(), vec![pkey], "naming the parent");

    let gate = outside(PlansFromOutside::Anyone, &hex_of(&pkey));
    let was = before(&b, &s, &dir, &pk);
    assert_eq!(
        open(&mut b, &mut s, &gate, true),
        Err(DrawRefusal::Outside(OutsideRefusal::RefusedMark)),
        "the stripped file would be bound to the row that names the refused parent"
    );
    unchanged(&b, &s, &dir, &pk, &was, "stripped file");
}

/// S11b G1, R17 (S11-08 in reverse order) — a world that first holds a mark's row from a file whose ancestry
/// was stripped, then admits the whole file, extends that row to the fuller lineage: a later plaque copy of
/// the child is refused for the parent's mark, as it is when the whole file arrives first.
#[test]
fn a_fuller_lineage_arriving_after_a_stripped_one_extends_the_row() {
    let _worlds = WorldsRootGuard::new("refused-reverse");
    let dir = root("refused-reverse");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let (parent, child, _) = parent_and_child(&mut a, &dir, me);
    let (pkey, ckey) = (parent.mark.expect("marked"), child.mark.expect("marked"));
    let bytes = crate::plan_file::encode(&child, &a.plan_tables).expect("a file");

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    let open = |b: &mut World, s: &mut PlayerSlot, strip: bool| {
        let mut incoming = crate::plan_file::decode(&bytes).expect("decodes");
        if strip {
            incoming.ancestors.clear();
        }
        let admitted = crate::plan_file::admit(incoming).expect("admitted");
        let seat = Seat { slot: s, index: 0, mode: PlayMode::Survival, web: false };
        drafting::hold_admitted(b, seat, admitted, &outside(PlansFromOutside::Anyone, ""), &dir, me).map(|_| ())
    };
    assert_eq!(open(&mut b, &mut s, true), Ok(()), "the stripped file first");
    assert!(b.plan_tables.marks.get(&ckey).expect("the child's row").ancestors.is_empty(), "a row naming no parent");
    assert_eq!(open(&mut b, &mut s, false), Ok(()), "then the whole file");
    let row = b.plan_tables.marks.get(&ckey).expect("the child's row");
    assert_eq!(row.ancestors.iter().flatten().map(|(_, m)| m.key).collect::<Vec<_>>(), vec![pkey], "the row now names the parent");

    let cell = (4, 70, 4);
    b.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&child));
    assert!(Refused::parse(&hex_of(&pkey)).refuses_plaque(&b, cell), "a later plaque copy is refused for the parent's mark");
}

/// The child's file from world `a` opened at a Drafting Table in `b` by `s`, its lineage replaced by `lineage`
/// when given (a file whose ancestry was stripped or rewritten): the Plan as held, or the refusal.
fn open_child(
    b: &mut World,
    s: &mut PlayerSlot,
    bytes: &[u8],
    lineage: Option<Vec<crate::plan_wash::Ancestor>>,
    dir: &std::path::Path,
    me: Owner,
) -> Result<PlanData, DrawRefusal> {
    let mut incoming = crate::plan_file::decode(bytes).expect("decodes");
    if let Some(lineage) = lineage {
        incoming.ancestors = lineage;
    }
    let admitted = crate::plan_file::admit(incoming).expect("admitted");
    let seat = Seat { slot: s, index: 0, mode: PlayMode::Survival, web: false };
    drafting::hold_admitted(b, seat, admitted, &outside(PlansFromOutside::Anyone, ""), dir, me)
}

/// S11b G3b, R17 (occupied place) — a world that holds a mark's row naming one verified parent, then admits the
/// same mark's file naming another verified parent at that same place, keeps both: a later plaque copy is
/// refused for either mark.
#[test]
fn a_lineage_naming_another_parent_at_the_same_place_keeps_both() {
    let _worlds = WorldsRootGuard::new("refused-conflict");
    let dir = root("refused-conflict");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let (parent, child, _) = parent_and_child(&mut a, &dir, me);
    let other = named_capture(&mut a, 20, 4, "Other Barn", &dir, me);
    let (pkey, ckey, okey) = (parent.mark.expect("marked"), child.mark.expect("marked"), other.mark.expect("marked"));
    let other_ancestor = Some((design_hash(&other), a.plan_tables.marks[&okey].mark(okey)));
    let bytes = crate::plan_file::encode(&child, &a.plan_tables).expect("a file");

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(2)));
    assert!(open_child(&mut b, &mut s, &bytes, Some(vec![other_ancestor]), &dir, me).is_ok(), "the file naming the other parent first");
    let keys = |b: &World| b.plan_tables.marks[&ckey].ancestors.iter().flatten().map(|(_, m)| m.key).collect::<Vec<_>>();
    assert_eq!(keys(&b), vec![okey], "a row naming the other parent");
    assert!(open_child(&mut b, &mut s, &bytes, None, &dir, me).is_ok(), "then the whole file");
    let got = keys(&b);
    assert!(got.contains(&pkey) && got.contains(&okey) && got.len() == 2, "the row keeps both parents' marks: {got:?}");

    let cell = (4, 70, 4);
    b.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&child));
    assert!(Refused::parse(&hex_of(&pkey)).refuses_plaque(&b, cell), "refused for the whole file's parent");
    assert!(Refused::parse(&hex_of(&okey)).refuses_plaque(&b, cell), "and for the first file's parent");
}

/// S11b G3b, R17 (merge at the cap) — a fuller lineage for a row already here, arriving when the tables have no
/// room for the longer row, is not bound to the shorter row: the Plan is held unmarked (as any mark the tables
/// cannot hold, T9) and the row stays as it was, so the check (`held_plan`) is the commit (`record`).
#[test]
fn a_fuller_lineage_past_the_table_cap_is_held_unmarked() {
    use crate::plan_tables::{MarkRow, MAX_TABLE_BYTES};
    let _worlds = WorldsRootGuard::new("refused-cap");
    let dir = root("refused-cap");
    let pk = persona();
    let me = Owner::Persona(pk);
    let mut a = World::new();
    let (_parent, child, _) = parent_and_child(&mut a, &dir, me);
    let ckey = child.mark.expect("marked");
    let bytes = crate::plan_file::encode(&child, &a.plan_tables).expect("a file");

    let mut b = World::new();
    let mut s = seat();
    s.inventory.set_slot(0, Some(paper(3)));
    let stripped = open_child(&mut b, &mut s, &bytes, Some(Vec::new()), &dir, me).expect("the stripped file first");
    assert_eq!(stripped.mark, Some(ckey), "held marked");
    // Both tables filled to 50 bytes short of the cap: a longer row (one more ancestor) cannot fit.
    let pad = MarkKey([0xEE; 32]);
    b.plan_tables.marks.insert(pad, MarkRow { design_hash: [0xEE; 32], sig: [0; 64], ancestors: Vec::new() });
    let room = MAX_TABLE_BYTES - b.plan_tables.encoded_bytes();
    b.plan_tables.marks.get_mut(&pad).unwrap().ancestors = vec![None; (room - 50) as usize];
    assert_eq!(MAX_TABLE_BYTES - b.plan_tables.encoded_bytes(), 50);
    let row_before = b.plan_tables.marks[&ckey].clone();
    let whole = open_child(&mut b, &mut s, &bytes, None, &dir, me).expect("the whole file is still taken");
    assert_eq!(whole.mark, None, "held unmarked: the row cannot name its parent within the cap");
    assert_eq!(b.plan_tables.marks[&ckey], row_before, "the row is as it was");
    assert!(b.plan_tables.encoded_bytes() <= MAX_TABLE_BYTES, "within the cap");
}
