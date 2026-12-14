//! What a joined maker is told when a shelf keeps room for others, and when a save commits and only then fails.

use super::*;
use crate::joiner_stage::{Cut, CUT, STAGED_JOINERS};

/// Every save from here stops with its `world.dat` in place and no joiner's record published.
fn stop_after_the_commit() {
    CUT.set(Some(Cut::AfterCommit));
}

/// The last save did stop there. Let the next one go through, and say so.
fn finish_the_publish(s: &mut Seat) {
    let staged = crate::save::world_dir(&s.j.hs.server.world_name).join(STAGED_JOINERS);
    assert!(staged.exists(), "the control: a joiner's record waits for its publish");
    CUT.set(None);
    s.j.hs.server.try_save().expect("the next save finishes it");
    assert!(!staged.exists());
}

/// A world saved with the drawing in it has the drawing, whatever goes wrong afterwards: the maker is told it is on the
/// shelf, and that it is off when it comes down the same way. Each is what the next open finds.
#[test]
fn a_save_that_commits_and_then_fails_still_leaves_and_takes_down() {
    let mut s = Seat::maker("commits-then-fails");
    s.open();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    let design = design_hash(&plan);
    stop_after_the_commit();
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
    assert_eq!((s.designs(), s.saved_designs()), (vec![design], vec![design]));
    assert!(s.world().plan_tables.marks.contains_key(&plan.mark.unwrap()), "with its mark");
    finish_the_publish(&mut s);

    s.open();
    stop_after_the_commit();
    assert_eq!(s.take_down(design), (true, 0));
    assert!(s.designs().is_empty() && s.saved_designs().is_empty());
    finish_the_publish(&mut s);
    assert_eq!(s.leave(&plan, &home), maker::LEFT, "nothing is left half done");
}

/// A visitor who has filled their half hears how to make room, before the press and after it. The next visitor leaves a
/// drawing as usual.
#[test]
fn a_visitor_past_their_half_is_told_and_the_next_one_is_not() {
    let mut s = Seat::maker("half");
    let key = s.key.unwrap();
    let (dir, plaque) = (s.dir.clone(), (s.plaque[0], s.plaque[1], s.plaque[2]));
    let hs = &mut s.j.hs.server;
    let library = crate::works::library::at_plaque(&hs.world, plaque).unwrap();
    for i in 0..shelf::LESSER_DRAWINGS / 2 {
        let plan = crate::test_integration::plan_tables::capture_row(&mut hs.world, 100 + 20 * i as i32, 2 + i as i32, block::STONE, &dir, Owner::Persona(key));
        let left = proof::leave_as_local_seat(&mut hs.world, &hs.ecs, &library, &dir, Owner::Persona(key), &plan).expect("room");
        shelf::settle(&mut hs.world, left);
    }
    let words = ShelfRefusal::MakersShare.words();
    let shown = s.open();
    assert!(!shown.may_leave);
    assert_eq!(shown.note.as_ref().and_then(|l| l.as_str().ok()), Some(words));
    let (plan, home) = s.draw(block::OAK_PLANKS);
    assert_eq!(s.leave(&plan, &home), words, "a changed game that asks all the same");
    assert!(!s.world().plan_tables.marks.contains_key(&plan.mark.unwrap()));

    let other = persona();
    (s.key, s.dir) = (Some(other), root("joined-shelf-half-other"));
    s.j.hs.server.players[s.j.i].verified_pubkey = Some(other);
    let shown = s.open();
    assert!(shown.may_leave && shown.note.is_none());
    let (plan, home) = s.draw(block::DIRT);
    assert_eq!(s.leave(&plan, &home), maker::LEFT);
    assert_eq!(s.designs().len(), shelf::LESSER_DRAWINGS / 2 + 1);
}

/// A world past three quarters of its room for marks refuses a drawing it has never heard of before it asks for a
/// signature, and keeps nothing.
#[test]
fn a_world_short_of_room_for_marks_refuses_a_drawing_from_elsewhere() {
    let mut s = Seat::maker("marks");
    s.open();
    let line = crate::plan_tables::MAX_TABLE_BYTES / 4 * 3;
    crate::test_integration::plan_tables::pad_marks(&mut s.world().plan_tables, line + 1, 5);
    let before = s.world().plan_tables.marks.len();
    let (plan, home) = s.draw(block::OAK_PLANKS);
    assert_eq!(s.leave(&plan, &home), ShelfRefusal::MarksFull.words());
    assert_eq!(s.world().plan_tables.marks.len(), before);
    assert_eq!(s.world().plan_keep.shelves().open_challenges(), 0);
    assert!(s.designs().is_empty());
}
