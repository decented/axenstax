//! What keeps a shelf open to everyone (`works::library_shelf::limits`), what a save that fails after its commit means
//! to a maker (`save_failure`), and a file that names one drawing from thousands of shelves.

use super::super::plan_keep_budget::cost;
use super::*;
use crate::plan_tables::MAX_TABLE_BYTES;
use crate::save_transaction::{Cut, CUT};
use crate::works::library_shelf::limits::merge_mark_row;
use crate::works::library_shelf::view::{self, Looker};
use crate::works_shelf_client::admitted_here;

const FULL: Library = Library { capacity: shelf::FULL_DRAWINGS, ..LESSER };
const HALF: usize = shelf::LESSER_DRAWINGS / 2;

/// `pk` leaves `plan` as a visitor does: the host's two halves, with the visitor's game signing between them.
fn visit(w: &mut World, library: &Library, dir: &Path, pk: [u8; 32], plan: &PlanData) -> Result<(), ShelfRefusal> {
    let p = proof::ask_to_leave(w, &ecs(), library, plan, pk)?;
    let sig = proof::sign(dir, Owner::Persona(pk), &p)?;
    let left = proof::leave(w, &ecs(), library, plan, pk, &p.nonce, &sig)?;
    shelf::settle(w, left);
    Ok(())
}

/// `n` drawings by `pk`, every one a design of its own, and none the same as another call's with another `from`.
fn several(w: &mut World, from: usize, n: usize, dir: &Path, pk: [u8; 32]) -> Vec<PlanData> {
    let tops = [block::STONE, block::DIRT, block::OAK_PLANKS, block::GLASS];
    (from..from + n).map(|i| drawn(w, 40 * i as i32, 2 + (i / 4) as i32, tops[i % 4], dir, pk)).collect()
}

/// Rule 8 — a visitor's own drawings fill half of a shelf at most, so whoever comes next finds room. It is half of that
/// shelf: one taken down makes room for another, and a full Library's half is larger.
#[test]
fn one_visitor_fills_half_a_shelf_and_others_still_find_room() {
    let dir = root("limits-half");
    let (mut w, a, b, c) = (World::new(), persona(), persona(), persona());
    let mine = several(&mut w, 0, HALF + 1, &dir, a);
    let theirs = several(&mut w, 12, HALF, &dir, b);
    let last = several(&mut w, 24, 1, &dir, c);
    for p in &mine[..HALF] {
        visit(&mut w, &LESSER, &dir, a, p).expect("their own half");
    }
    let (kept, next) = (w.plan_keep.bodies().count(), &mine[HALF]);
    assert_eq!(visit(&mut w, &LESSER, &dir, a, next), Err(ShelfRefusal::MakersShare));
    assert_eq!((w.plan_keep.bodies().count(), w.plan_keep.shelves().open_challenges()), (kept, 0), "nothing is kept or asked");

    shelf::take_down(&mut w, AT, &design_hash(&mine[0]), Remover::Persona(a)).unwrap();
    visit(&mut w, &LESSER, &dir, a, next).expect("one came down");
    assert_eq!(visit(&mut w, &LESSER, &dir, a, &mine[0]), Err(ShelfRefusal::MakersShare));
    for p in &theirs {
        visit(&mut w, &LESSER, &dir, b, p).expect("room for somebody else");
    }
    assert_eq!(visit(&mut w, &LESSER, &dir, c, &last[0]), Err(ShelfRefusal::ShelfFull));

    visit(&mut w, &FULL, &dir, a, &mine[0]).expect("a full Library's half is larger");
    assert_eq!(names(&w, &LESSER).len(), shelf::LESSER_DRAWINGS + 1, "and a shelf past a limit keeps what it holds");
}

/// The player on the computer that keeps the world fills the shelf as they like, whatever is already on it, and that
/// takes no visitor's right to leave the last one.
#[test]
fn the_player_on_the_keeps_own_computer_is_held_to_no_half() {
    let dir = root("limits-here");
    let (mut w, me, visitor) = (World::new(), persona(), persona());
    let mine = several(&mut w, 0, shelf::LESSER_DRAWINGS - 1, &dir, me);
    for p in &mine {
        leave(&mut w, &LESSER, &dir, me, p).expect("theirs to fill");
    }
    let theirs = several(&mut w, 24, 1, &dir, visitor);
    visit(&mut w, &LESSER, &dir, visitor, &theirs[0]).expect("a visitor's first");
    assert_eq!(names(&w, &LESSER).len(), shelf::LESSER_DRAWINGS);
}

/// The window tells a visitor past their half before they press, and says how to make room without any number. Nobody
/// else's window changes, and nor does the window at the computer that keeps the world.
#[test]
fn the_window_says_so_to_that_visitor_alone() {
    let dir = root("limits-window");
    let (mut w, a, b) = (World::new(), persona(), persona());
    for p in several(&mut w, 0, HALF, &dir, a) {
        visit(&mut w, &LESSER, &dir, a, &p).unwrap();
    }
    let seen = |who: &Looker<'_>| {
        let (s, _) = view::shelf(&w, &LESSER, who).unwrap();
        (s.may_leave, s.note.map(|n| n.as_str().unwrap().to_string()))
    };
    let words = ShelfRefusal::MakersShare.words();
    assert_eq!(seen(&Looker { persona: Some(&a), ..Looker::default() }), (false, Some(words.into())));
    assert_eq!(seen(&Looker { persona: Some(&b), ..Looker::default() }), (true, None));
    assert_eq!(seen(&Looker { persona: Some(&a), here: true, ..Looker::default() }), (true, None));
    assert!(!words.chars().any(|c| c.is_ascii_digit()) && !words.contains("half"), "{words}");
}

/// A copy of the world records no maker, so nobody's half is spent in it.
#[test]
fn rows_with_no_maker_fill_nobodys_half() {
    let _g = WorldsRootGuard::new("library-limits-copy");
    let dir = root("limits-copy");
    let a = persona();
    let mut h = fresh("w");
    let w = &mut h.server.world;
    let mine = several(w, 0, HALF + 1, &dir, a);
    for p in &mine[..HALF] {
        visit(w, &LESSER, &dir, a, p).unwrap();
    }
    h.server.try_save().unwrap();
    let packed = crate::world_archive::pack_world(&WorldMeta::new("w"), &saved("w"), &World::new(), &[]).unwrap();
    write_saved("w", &crate::world_archive::unpack_world_for_import(&packed, &mut World::new()).unwrap().1);
    let w = &mut reopen("w").server.world;
    assert_eq!(names(w, &LESSER).len(), HALF);
    visit(w, &LESSER, &dir, a, &mine[HALF]).expect("nobody's drawings but the world's");
}

/// The largest first, so that what comes off a shelf always makes room for what goes on.
fn by_size(mut plans: Vec<PlanData>) -> Vec<PlanData> {
    plans.sort_by_key(|p| std::cmp::Reverse(cost(p)));
    plans
}

/// The world's shelves hold half of its share for kept Plans between them, whoever left the drawings, so a building and
/// its plaque always have the other half. One body on two shelves counts once, and goes on the second for nothing.
#[test]
fn the_shelves_hold_half_of_the_worlds_share_and_buildings_have_the_rest() {
    let dir = root("limits-share");
    let (mut w, a, b) = (World::new(), persona(), persona());
    let mut plans = several(&mut w, 0, 2, &dir, a);
    plans.extend(several(&mut w, 12, 2, &dir, b));
    let maker = |p: &PlanData, plans: &[PlanData]| if plans[..2].iter().any(|q| q.mark == p.mark) { a } else { b };
    let sorted = by_size(plans.clone());
    let [p, q, r, building] = [0, 1, 2, 3].map(|i| sorted[i].clone());
    let _share = ShareForTest::set(2 * (cost(&p) + cost(&q)));
    for d in [&p, &q] {
        visit(&mut w, &LESSER, &dir, maker(d, &plans), d).expect("within half");
    }
    assert_eq!(visit(&mut w, &LESSER, &dir, maker(&r, &plans), &r), Err(ShelfRefusal::ShelvesFull));
    // The player at the Keep's own computer needs the world's other half for its buildings as much as anyone.
    assert_eq!(leave(&mut w, &LESSER, &dir, maker(&r, &plans), &r), Err(ShelfRefusal::ShelvesFull));
    assert_eq!(w.plan_keep.bodies().count(), 2, "nothing is kept");
    assert_eq!(plan_keep::would_fit(&w, &ecs(), &building), Ok(()), "a building still begins");

    let elsewhere = Library { at: ShelfAt { place: PlaceKey::new(40, 40), incarnation: 1 }, ..LESSER };
    visit(&mut w, &elsewhere, &dir, maker(&p, &plans), &p).expect("the same body, on another shelf");
    shelf::take_down(&mut w, AT, &design_hash(&p), Remover::Owner).unwrap();
    assert_eq!(visit(&mut w, &LESSER, &dir, maker(&r, &plans), &r), Err(ShelfRefusal::ShelvesFull), "the other shelf still holds it");
    shelf::take_down(&mut w, elsewhere.at, &design_hash(&p), Remover::Owner).unwrap();
    visit(&mut w, &LESSER, &dir, maker(&r, &plans), &r).expect("room again");
}

/// A drawing whose body a plaque names too counts among the shelves' all the same. So breaking the plaque afterwards
/// takes the shelves past nothing, and a plaque put up first lets nobody leave more than half.
#[test]
fn a_body_a_plaque_also_names_counts_so_a_broken_plaque_passes_no_line() {
    let dir = root("limits-plaque");
    let (mut w, a) = (World::new(), persona());
    let plans = by_size(several(&mut w, 0, 3, &dir, a));
    let [p, q, r] = [&plans[0], &plans[1], &plans[2]];
    let half = cost(p) + cost(q);
    let _share = ShareForTest::set(2 * half);
    for (x, d) in plans.iter().enumerate() {
        plan_keep::install_built(&mut w, (x as i32, 90, 0), d);
    }
    visit(&mut w, &LESSER, &dir, a, p).unwrap();
    visit(&mut w, &LESSER, &dir, a, q).unwrap();
    assert_eq!(w.plan_keep.bodies().count(), 3, "each body once, whoever names it");
    assert_eq!(visit(&mut w, &LESSER, &dir, a, r), Err(ShelfRefusal::ShelvesFull), "though the world keeps that body already");

    for x in 0..3 {
        plan_keep::retire_cell(&mut w, (x, 90, 0));
    }
    assert_eq!(names(&w, &LESSER).len(), 2, "the drawings outlast their plaques");
    let held: u64 = w.plan_keep.bodies().map(|(_, b)| b.len() as u64).sum();
    assert!(held <= half, "{held} bytes only the shelf names, {half} allowed");
}

/// A save written before there was a limit, or under a larger one, opens with every drawing it holds and saves them
/// again. Only a new one is refused.
#[test]
fn a_save_past_the_lines_keeps_every_drawing_and_refuses_new_ones() {
    let _g = WorldsRootGuard::new("library-limits-old-save");
    let dir = root("limits-old-save");
    let a = persona();
    let mut h = fresh("w");
    let w = &mut h.server.world;
    let plans = by_size(several(w, 0, HALF + 2, &dir, a));
    for p in &plans[..=HALF] {
        visit(w, &FULL, &dir, a, p).unwrap();
    }
    h.server.try_save().unwrap();
    let field = saved("w").library_shelves;
    let (held, next) = (plans[..=HALF].iter().map(cost).sum::<u64>(), &plans[HALF + 1]);
    let _share = ShareForTest::set(held + cost(next));
    let mut h = reopen("w");
    h.server.try_save().unwrap();
    assert_eq!(saved("w").library_shelves, field, "every row, as it was");
    let w = &mut h.server.world;
    assert_eq!(names(w, &LESSER).len(), HALF + 1);
    assert_eq!(visit(w, &LESSER, &dir, a, next), Err(ShelfRefusal::MakersShare));
    assert_eq!(visit(w, &FULL, &dir, a, next), Err(ShelfRefusal::ShelvesFull));
    let elsewhere = Library { at: ShelfAt { place: PlaceKey::new(40, 40), incarnation: 1 }, ..LESSER };
    visit(w, &elsewhere, &dir, a, &plans[0]).expect("a drawing the shelves hold already adds nothing");
}

/// The shelf alone refuses a Plan with two blocks at one spot, or more blocks than its box has spots: a small building
/// cannot be made into a body of any size. A plaque still keeps such a Plan, because two shipped ones are like that.
#[test]
fn two_blocks_in_one_spot_are_refused_by_the_shelf_alone() {
    let dir = root("limits-spot");
    let (mut w, pk) = (World::new(), persona());
    let plan = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let mut twice = plan.clone();
    let spots = usize::from(plan.width) * usize::from(plan.depth) * usize::from(plan.height);
    let first = plan.cells[0];
    if plan.cells.len() == spots {
        twice.cells.pop();
    }
    twice.cells.push(first);
    assert!(twice.cells.len() <= spots);
    let mut packed = plan.clone();
    packed.cells = vec![first; spots + 1];
    for (x, p) in [twice, packed].iter().enumerate() {
        assert!(crate::plan_wash::is_keepable(&washed(p), crate::plan_wash::blocks()), "the control: a keep takes it");
        assert_eq!(visit(&mut w, &LESSER, &dir, pk, p), Err(ShelfRefusal::SharedSpot));
        assert_eq!(leave(&mut w, &LESSER, &dir, pk, p), Err(ShelfRefusal::SharedSpot));
        assert!(w.plan_keep.is_empty());
        let cell = (x as i32, 90, 0);
        plan_keep::install_built(&mut w, cell, p);
        assert_eq!(w.plan_keep.bodies().count(), 1, "its plaque does");
        plan_keep::retire_cell(&mut w, cell);
    }
    visit(&mut w, &LESSER, &dir, pk, &plan).expect("the drawing as it was captured");
}

/// Drawings from elsewhere bring a mark's row each, and rows are never deleted. Past three quarters of the tables' cap a
/// new one is refused, so a capture made here still gets its mark, and may itself be left.
#[test]
fn marks_that_come_with_drawings_leave_room_for_captures() {
    let dir = root("limits-marks");
    let (mut w, mut home, pk) = (World::new(), World::new(), persona());
    let [early, late] = [(0, block::STONE), (10, block::DIRT)].map(|(x, top)| capture(&mut home, x, top, &dir, Owner::Persona(pk)));
    let admitted = |p: &PlanData| admitted_here(p, &home.plan_tables, &dir, pk).expect("theirs");
    assert_eq!(merge_mark_row(&mut w, &admitted(&early)), Ok(()));
    visit(&mut w, &LESSER, &dir, pk, &early).unwrap();
    shelf::take_down(&mut w, AT, &design_hash(&early), Remover::Persona(pk)).unwrap();
    assert!(w.plan_tables.marks.contains_key(&early.mark.unwrap()), "copies people hold are vouched for still");

    super::super::plan_tables::pad_marks(&mut w.plan_tables, MAX_TABLE_BYTES / 4 * 3 + 1, 5);
    let before = w.plan_tables.marks.len();
    assert_eq!(merge_mark_row(&mut w, &admitted(&late)), Err(ShelfRefusal::MarksFull));
    assert_eq!(w.plan_tables.marks.len(), before);
    assert_eq!(merge_mark_row(&mut w, &admitted(&early)), Ok(()), "a mark known here adds no row");
    let mut wrong = admitted(&early);
    wrong.plan = late.clone();
    assert_eq!(merge_mark_row(&mut w, &wrong), Err(ShelfRefusal::Failed), "another design's mark is no matter of room");

    let here = capture(&mut w, 60, block::GLASS, &dir, Owner::Persona(pk));
    checked_row(&w, &here);
    let own = admitted_here(&here, &w.plan_tables, &dir, pk).unwrap();
    assert_eq!(merge_mark_row(&mut w, &own), Ok(()));
    visit(&mut w, &LESSER, &dir, pk, &here).expect("left as ever");
    assert!(w.plan_tables.encoded_bytes() < MAX_TABLE_BYTES);
}

// ── A save that commits and then fails ──────────────────────────────

/// What `save_landed` says is what the next open finds, wherever the disk gives out. Every sync of the world's own
/// folder fails in turn, and every one after it, for a drawing left and for one taken down.
#[test]
fn a_save_is_called_lost_only_when_the_next_open_has_lost_it() {
    let _g = WorldsRootGuard::new("library-limits-sync");
    let dir = root("limits-sync");
    let pk = persona();
    let mut h = fresh("w");
    let plan = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    let design = design_hash(&plan);
    h.server.try_save().unwrap();
    let folder = crate::save::world_dir("w");
    let on_disk = || names(&reopen("w").server.world, &LESSER).len();
    let mut seen = std::collections::BTreeSet::new();
    for nth in 1.. {
        assert!(nth < 60, "the save never stopped syncing");
        let left = leave_as_local_seat(&mut h.server.world, &ecs(), &LESSER, &dir, Owner::Persona(pk), &plan).unwrap();
        let (landed, failed) = {
            let fault = crate::fsync::tests::fail_directory_on_match(&folder, nth);
            (h.server.save_landed().is_ok(), fault.failures() > 0)
        };
        assert_eq!(on_disk(), usize::from(landed), "left, sync {nth}");
        if !landed {
            shelf::withdraw(&mut h.server.world, left);
            h.server.try_save().expect("the next save goes through");
            seen.insert((landed, failed));
            continue;
        }
        shelf::settle(&mut h.server.world, left);
        h.server.try_save().expect("the next save goes through");
        let taken = shelf::take_down(&mut h.server.world, AT, &design, Remover::Owner).unwrap();
        let down = {
            let _fault = crate::fsync::tests::fail_directory_on_match(&folder, nth);
            h.server.save_landed().is_ok()
        };
        assert_eq!(on_disk(), usize::from(!down), "taken down, sync {nth}");
        if !down {
            shelf::put_back(&mut h.server.world, taken);
            shelf::take_down(&mut h.server.world, AT, &design, Remover::Owner).unwrap();
        }
        h.server.try_save().expect("the next save goes through");
        seen.insert((landed, failed));
        if !failed {
            break;
        }
    }
    assert!(seen.contains(&(false, true)) && seen.contains(&(true, true)), "a failure on each side of the commit: {seen:?}");
}

/// The two sides of the commit, one step apart: stopped with the new `world.dat` in place and its undo folder still
/// there, the next open goes back, so nothing was saved. Stopped after that folder went, everything was.
#[test]
fn an_undo_folder_decides_whether_a_failed_save_was_one() {
    let _g = WorldsRootGuard::new("library-limits-undo");
    let dir = root("limits-undo");
    let pk = persona();
    let mut h = fresh("w");
    let plan = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    h.server.try_save().unwrap();
    for (cut, stays) in [(Cut::Prepared, false), (Cut::Data, false), (Cut::Committed, true)] {
        let left = leave_as_local_seat(&mut h.server.world, &ecs(), &LESSER, &dir, Owner::Persona(pk), &plan).unwrap();
        CUT.set(Some(cut));
        let landed = h.server.save_landed();
        CUT.set(None);
        assert_eq!(landed.is_ok(), stays, "{cut:?}: {landed:?}");
        assert_eq!(names(&reopen("w").server.world, &LESSER).len(), usize::from(stays), "{cut:?}");
        if stays {
            shelf::settle(&mut h.server.world, left);
        } else {
            shelf::withdraw(&mut h.server.world, left);
        }
    }
    assert_eq!(names(&h.server.world, &LESSER).len(), 1);
}

// ── A file with a great many shelves ────────────────────────────────

/// How many bodies `work` inflated and hashed to check the shelves' rows.
fn bodies_checked(work: impl FnOnce()) -> usize {
    shelf::save::BODY_CHECKS.set(0);
    work();
    shelf::save::BODY_CHECKS.get()
}

/// A hand-made file can name one drawing from 11,000 shelves inside the field's cap. Each pass over the file checks that
/// drawing's body once, so opening it costs what the bodies cost and not what the rows do.
#[test]
fn a_body_is_checked_once_however_many_shelves_name_it() {
    let _g = WorldsRootGuard::new("library-limits-many");
    let dir = root("limits-many");
    let _ = saved_library(&dir);
    let good = saved("w");
    let one = shelf::Drawing { mark: None, maker: None, parents: Vec::new(), ..rows(&good.library_shelves)[0].1[0].clone() };
    const SHELVES: u32 = 11_000;
    let many: Vec<Row> = (1..=SHELVES).map(|incarnation| (ShelfAt { incarnation, ..AT }, vec![one.clone()])).collect();
    let mut hostile = field(&many);
    assert!(hostile.as_ref().unwrap().rows.len() as u64 <= shelf::save::MAX_SHELVES_BYTES, "inside the cap");

    assert_eq!(bodies_checked(|| assert!(!shelf::save::wash_at_rest(&mut hostile, &good.plan_keep), "every row stands up")), 1);
    assert_eq!(bodies_checked(|| shelf::save::scrub(&mut hostile, &good.plan_keep)), 1);
    assert_eq!(rows(&hostile).len(), SHELVES as usize);

    let mut s = saved_as(&good);
    s.library_shelves = hostile;
    write_saved("w", &s);
    let mut shown = 0;
    let checked = bodies_checked(|| {
        let last = Library { at: ShelfAt { incarnation: SHELVES, ..AT }, ..LESSER };
        shown = names(&reopen("w").server.world, &last).len();
    });
    assert_eq!(shown, 1);
    assert!((1..10).contains(&checked), "{checked} checks to open it: one for each pass");

    // Rows that lie about the body's design are dropped for the price of the same one check.
    let mut lies: Vec<Row> = many;
    for (_, drawings) in lies.iter_mut().skip(1) {
        drawings[0].design = [7; 32];
    }
    let mut lying = field(&lies);
    assert_eq!(bodies_checked(|| assert!(shelf::save::wash_at_rest(&mut lying, &good.plan_keep))), 1);
    assert_eq!(rows(&lying).len(), 1);
}
