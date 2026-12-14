//! A Library's shelf on this computer's own world through the real game (local GPU; Spec W §3.7a): a save that commits
//! and only then fails has still left the drawing, or taken it down, and one that changed nothing has not.
use super::plan_maker::{capture_at_seat_0, held};
use super::plaque_window::boot;
use super::*;
use crate::local_routing::LocalRouting;
use crate::places::state::PlaceKey;
use crate::save_transaction::{Cut, CUT};
use crate::works::library_shelf::{self as shelf, Library, ShelfAt, ShelfRefusal, LESSER_DRAWINGS};

/// The drawings on `library`'s shelf in this game's world, and in the world its own save holds.
fn shelves(hg: &HeadlessGame, library: &Library) -> (usize, usize) {
    let count = |w: &crate::world::World| shelf::list(w, library, None).unwrap().len();
    let mut opened = crate::world::World::new();
    crate::save_transaction::recover(&crate::save::world_dir(&hg.state.world_name)).expect("recovers");
    crate::save::load_world(&hg.state.world_name, &mut opened).expect("opens");
    (count(&hg.state.world), count(&opened))
}

/// Run `press` with every save stopped at `cut`.
fn stopped_at<T>(cut: Cut, press: impl FnOnce() -> T) -> T {
    CUT.set(Some(cut));
    let said = press();
    CUT.set(None);
    said
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_local_shelf_believes_the_disk_after_a_failed_save() {
    let pk = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(pk)), || {
        let mut hg = boot("library-local", LocalRouting::Standalone);
        let slot = capture_at_seat_0(&mut hg, 400);
        let plan = held(&hg, slot);
        let (design, mark) = (crate::plan_wash::design_hash(&plan), plan.mark.expect("marked"));
        let at = ShelfAt { place: PlaceKey::new(2, -3), incarnation: 1 };
        let library = Library { at, standing: true, alive: true, capacity: LESSER_DRAWINGS };
        hg.state.save_live_world().expect("the first save");

        let said = stopped_at(Cut::Data, || hg.state.leave_drawing_here(0, &library, slot));
        assert_eq!((said, shelves(&hg, &library)), (Err(ShelfRefusal::NotSaved), (0, 0)), "nothing changed");
        let said = stopped_at(Cut::Committed, || hg.state.leave_drawing_here(0, &library, slot));
        assert_eq!((said, shelves(&hg, &library)), (Ok(()), (1, 1)), "saved before it failed");
        assert!(hg.state.world.plan_tables.marks.contains_key(&mark));

        let said = stopped_at(Cut::Data, || hg.state.take_drawing_down_here(&library, &design));
        assert_eq!((said, shelves(&hg, &library)), (shelf::STILL_HERE, (1, 1)));
        let said = stopped_at(Cut::Committed, || hg.state.take_drawing_down_here(&library, &design));
        assert_eq!((said, shelves(&hg, &library)), (crate::works_shelf_client::TAKEN_DOWN, (0, 0)));
        hg.state.save_live_world().expect("and the next save goes through");
    });
}

/// An autosave under way holds the world from before the press. The drawing shows, or comes down, with
/// the press's own save, which waits for that one first.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_local_shelf_waits_for_an_autosave_under_way() {
    let pk = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(pk)), || {
        let mut hg = boot("library-saving", LocalRouting::Standalone);
        let slot = capture_at_seat_0(&mut hg, 400);
        let design = crate::plan_wash::design_hash(&held(&hg, slot));
        let at = ShelfAt { place: PlaceKey::new(2, -3), incarnation: 1 };
        let library = Library { at, standing: true, alive: true, capacity: LESSER_DRAWINGS };
        hg.state.save_live_world().expect("the first save");
        let dir = crate::save::world_dir(&hg.state.world_name);

        let released = super::background_save::held_autosave(&mut hg);
        let said = hg.state.leave_drawing_here(0, &library, slot);
        assert!(released.join().unwrap(), "the press waited");
        assert_eq!((said, shelves(&hg, &library)), (Ok(()), (1, 1)));
        assert!(!dir.join("autosave/world.dat").exists(), "the older moment is gone");

        let released = super::background_save::held_autosave(&mut hg);
        let said = stopped_at(Cut::Data, || hg.state.take_drawing_down_here(&library, &design));
        assert!(released.join().unwrap());
        assert_eq!((said, shelves(&hg, &library)), (shelf::STILL_HERE, (1, 1)), "nothing changed");
    });
}
