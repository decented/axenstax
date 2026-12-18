//! Tier 3 S6a step F3a — taking a copy by the rule alone (decisions 7, 8 and 9): `plan_copy::quote` (what the
//! plaque window draws) and `plan_copy::take_local` (the one purchase action the button, the pointer and
//! controller A all reach). The plan's "Price" and "Taking a copy" tests that drive the rule; the window and
//! controller legs, and the tests the plan marks local GPU, are step F3b's.
//!
//! The rig: the authority's world of a `TestHost` (its keep keeps), a plaque bound through the keep's own
//! install (`plan_keep::install_built`, what `complete_build` calls) or a real build, and a headless
//! `PlayerSlot` standing a few blocks off and looking at the plaque, so the reach check casts the seat's own
//! targeting ray. Each test runs under its own worlds root, so the Plan store is the test's own.

use super::free_provenance::{free_world, key, rungs};
use super::places::{break_hearth, host as places_host, place_hearth, FOUNDER};
use super::plan_keep::{build, design, host};
use crate::block;
use crate::item::{Item, ItemStack, MaterialId};
use crate::plan::{marker, PlanData};
use crate::plan_copy::{offered, quote, take_local, CopyRefusal, PaperAt, Quote, Seat, Shown, FREE_HERE};
use crate::plan_copy::handed_unmarked as handed;
use crate::plan_wash::washed;
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::places::state::{PlaceKey, RungState, FULL};
use crate::save::WorldsRootGuard;
use crate::test_harness::TestHost;
use glam::Vec3;

pub(super) type Cell = (i32, i32, i32);
const Y: i32 = 80;

/// Clear the box `from..=to` to air (the rig's terrain is seed 42's).
pub(super) fn clear(h: &mut TestHost, from: Cell, to: Cell) {
    for x in from.0..=to.0 {
        for y in from.1..=to.1 {
            for z in from.2..=to.2 {
                h.set_block(x, y, z, block::AIR);
            }
        }
    }
}

/// A plaque at `cell` with its lineage row, bound to `plan`'s award by the keep's own install (what
/// `complete_build` calls after the row), with air round it. Returns the award.
pub(super) fn plaque(h: &mut TestHost, plan: &PlanData, cell: Cell) -> PlanData {
    clear(h, (cell.0 - 4, cell.1 - 2, cell.2 - 4), (cell.0 + 4, cell.1 + 2, cell.2 + 4));
    h.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    h.server.world.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(plan));
    crate::plan_keep::install_built(&mut h.server.world, cell, plan);
    let award = washed(plan);
    assert_eq!(h.server.world.plan_keep.binding(cell).map(|b| b.marker), Some(marker(&award)), "bound");
    award
}

/// The centre of `cell`.
pub(super) fn centre(cell: Cell) -> Vec3 {
    Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5)
}

/// Turn `s` to look at `target`.
pub(super) fn look_at(s: &mut PlayerSlot, target: Vec3) {
    let d = target - s.player.eye_pos();
    s.camera.yaw = (-d.x).atan2(-d.z);
    s.camera.pitch = d.y.atan2((d.x * d.x + d.z * d.z).sqrt());
}

/// Stand `s` with its eye at `eye`, looking at the centre of `cell`.
pub(super) fn stand(s: &mut PlayerSlot, eye: Vec3, cell: Cell) {
    let height = s.player.eye_pos() - s.player.pos;
    s.player.pos = eye - height;
    look_at(s, centre(cell));
}

/// A fresh seat 3 blocks south of `cell`, eye level with its centre, looking at it, with an empty window.
pub(super) fn seat_at(cell: Cell) -> PlayerSlot {
    let mut s = PlayerSlot::new(0, Vec3::ZERO, 1.0);
    stand(&mut s, centre(cell) + Vec3::new(0.0, 0.0, 3.0), cell);
    s
}

pub(super) fn paper(n: u8) -> ItemStack {
    ItemStack::new_block(block::BLUEPRINT_PAPER, n)
}

/// The seat's whole window: the bag, the off-hand, the grid, the result and the cursor.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Window {
    bag: Vec<Option<ItemStack>>,
    offhand: Option<ItemStack>,
    grid: [[Option<ItemStack>; 3]; 3],
    result: Option<ItemStack>,
    cursor: Option<ItemStack>,
}

pub(super) fn window(s: &PlayerSlot) -> Window {
    Window {
        bag: (0..36).map(|i| s.inventory.slot(i).cloned()).collect(),
        offhand: s.offhand.clone(),
        grid: s.crafting_ui.grid.clone(),
        result: s.crafting_ui.result.clone(),
        cursor: s.crafting_ui.cursor_item.clone(),
    }
}

/// Every Plan in the seat's bag.
pub(super) fn plans(s: &PlayerSlot) -> Vec<PlanData> {
    (0..36)
        .filter_map(|i| match s.inventory.slot(i).map(|st| &st.item) {
            Some(Item::Plan(p)) => Some((**p).clone()),
            _ => None,
        })
        .collect()
}

/// The Blueprint Paper the seat holds anywhere in its window.
pub(super) fn paper_held(s: &PlayerSlot) -> u32 {
    let w = window(s);
    w.bag.iter().chain([&w.offhand, &w.cursor]).chain(w.grid.iter().flatten())
        .flatten()
        .filter(|st| st.item == Item::Block(block::BLUEPRINT_PAPER))
        .map(|st| u32::from(st.count))
        .sum()
}

/// The quote seat `s` (index 0, `mode`, native) is drawn at `cell`.
pub(super) fn quote_of(h: &mut TestHost, s: &mut PlayerSlot, mode: PlayMode, cell: Cell) -> Result<Quote, CopyRefusal> {
    quote(&mut h.server.world, &Seat { slot: s, index: 0, mode, web: false }, cell)
}

/// Seat `s` presses under `shown`.
pub(super) fn press(h: &mut TestHost, s: &mut PlayerSlot, mode: PlayMode, cell: Cell, shown: Shown) -> Result<(), CopyRefusal> {
    let registry = crate::block::BlockRegistry::new();
    take_local(&mut h.server.world, &registry, Seat { slot: s, index: 0, mode, web: false }, cell, shown)
}

/// The quote drawn, then a press made under it: what a Survival seat sees and gets.
pub(super) fn buy(h: &mut TestHost, s: &mut PlayerSlot, cell: Cell) -> (Quote, Result<(), CopyRefusal>) {
    let q = quote_of(h, s, PlayMode::Survival, cell).expect("a quote");
    (q, press(h, s, PlayMode::Survival, cell, q.shown()))
}

/// A paid plaque (pace 0: no Place gives anything) of a design no seat has held, and its award.
fn paid_plaque(name: &str) -> (TestHost, Cell, PlanData) {
    let mut h = host();
    let cell = (8, Y, 8);
    let award = plaque(&mut h, &design(name, 3), cell);
    (h, cell, award)
}

/// After one copy: exactly one Plan, the award as a plaque hands it out (S11-03, `handed`), and `window` as
/// asserted by the caller.
fn assert_one_copy(s: &PlayerSlot, award: &PlanData, what: &str) {
    assert_eq!(plans(s), vec![handed(award)], "{what}: one Plan, the award");
}

/// A seat with two paper standing just outside `cell`'s first open face (an air neighbour), looking at it: the
/// rig for a plaque some other test built wherever its build put it.
pub(super) fn seat_facing(world: &crate::world::World, cell: Cell) -> PlayerSlot {
    let open = [(0, 1, 0), (0, 0, 1), (0, 0, -1), (1, 0, 0), (-1, 0, 0)]
        .into_iter()
        .find(|d: &Cell| world.get_block(cell.0 + d.0, cell.1 + d.1, cell.2 + d.2) == block::AIR)
        .expect("the plaque has an open face");
    let mut s = PlayerSlot::new(0, Vec3::ZERO, 1.0);
    stand(&mut s, centre(cell) + Vec3::new(open.0 as f32, open.1 as f32, open.2 as f32) * 0.9, cell);
    s.inventory.set_slot(0, Some(paper(2)));
    s
}

/// A Survival seat at `cell` (`seat_facing`) presses under what the window would show (the binding's marker,
/// or none, and the price there): the result and the seat, whose window before the press is also returned.
pub(super) fn try_copy(world: &mut crate::world::World, cell: Cell) -> (Result<(), CopyRefusal>, PlayerSlot, Window) {
    let mut s = seat_facing(world, cell);
    let before = window(&s);
    let shown = Shown {
        marker: world.plan_keep.binding(cell).map_or([0; 32], |b| b.marker),
        mark: world.architect_plaques.get(&cell).and_then(|p| p.mark),
        free: crate::places::copy_is_free(world, cell.0, cell.2),
    };
    let registry = crate::block::BlockRegistry::new();
    let got = take_local(world, &registry, Seat { slot: &mut s, index: 0, mode: PlayMode::Survival, web: false }, cell, shown);
    (got, s, before)
}

/// No copy at `cell`: refused `want`, and the seat's whole window (its paper) as it was.
pub(super) fn takes_nothing(world: &mut crate::world::World, cell: Cell, want: CopyRefusal, what: &str) {
    let (got, s, before) = try_copy(world, cell);
    assert_eq!(got, Err(want), "{what}");
    assert_eq!(window(&s), before, "{what}: no paper taken");
}

/// A copy at `cell`: the one Plan it puts in the seat's bag.
pub(super) fn copy_taken(world: &mut crate::world::World, cell: Cell, what: &str) -> PlanData {
    let (got, s, _) = try_copy(world, cell);
    assert_eq!(got, Ok(()), "{what}");
    let mut got = plans(&s);
    assert_eq!(got.len(), 1, "{what}: one Plan");
    got.pop().unwrap()
}

// ── Taking a copy ────────────────────────────────────────────────────

#[test]
fn a_local_seat_takes_a_copy_and_pays_one_paper() {
    let _root = WorldsRootGuard::new("f3a-pays-one-paper");
    let (mut h, cell, award) = paid_plaque("Pays one paper");
    let iron = || ItemStack::new_material(MaterialId::IronIngot, 1);

    // Paper only in the grid (a stack of two in the player grid): one goes, the result is recomputed.
    let mut s = seat_at(cell);
    s.crafting_ui.grid[1][1] = Some(paper(2));
    assert_eq!(crate::plan_copy::paper_at(&s), Some(PaperAt::Grid(4)));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()), "grid only");
    assert_eq!(s.crafting_ui.grid[1][1], Some(paper(1)), "grid only: one sheet taken");
    assert_one_copy(&s, &award, "grid only");

    // Only on the cursor; only in the off-hand.
    let mut s = seat_at(cell);
    s.crafting_ui.cursor_item = Some(paper(1));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!(s.crafting_ui.cursor_item, None, "cursor only: its sheet taken");
    assert_one_copy(&s, &award, "cursor only");
    let mut s = seat_at(cell);
    s.offhand = Some(paper(3));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!(s.offhand, Some(paper(2)), "off-hand only");
    assert_one_copy(&s, &award, "off-hand only");

    // Two bag stacks: the selected slot's goes first, even when another stack sits in a lower slot.
    let mut s = seat_at(cell);
    s.hotbar_slot = 3;
    s.inventory.set_slot(1, Some(paper(4)));
    s.inventory.set_slot(3, Some(paper(4)));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.inventory.slot(1).cloned(), s.inventory.slot(3).cloned()), (Some(paper(4)), Some(paper(3))), "the selected slot pays");
    assert_one_copy(&s, &award, "two bag stacks");

    // Paper in the grid (a live recipe) and on the cursor: the grid's goes and the result is recomputed.
    let mut s = seat_at(cell);
    s.crafting_ui.grid[0][1] = Some(iron());
    s.crafting_ui.grid[1][1] = Some(paper(1));
    s.crafting_ui.update_result();
    assert!(s.crafting_ui.result.is_some(), "the Drafting Stamp recipe is live");
    s.crafting_ui.cursor_item = Some(paper(1));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.crafting_ui.grid[1][1].clone(), s.crafting_ui.cursor_item.clone()), (None, Some(paper(1))), "the grid pays before the cursor");
    assert_eq!(s.crafting_ui.result, None, "the result is recomputed");

    // Two grid cells: the earlier in row-major order goes; the grid and its result exactly.
    let mut s = seat_at(cell);
    s.crafting_ui.grid[0][2] = Some(paper(1));
    s.crafting_ui.grid[1][0] = Some(paper(1));
    s.crafting_ui.update_result();
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    let mut expected = crate::craft_ui::CraftingUi::new();
    expected.grid[1][0] = Some(paper(1));
    expected.update_result();
    assert_eq!((s.crafting_ui.grid.clone(), s.crafting_ui.result.clone()), (expected.grid, expected.result), "row-major");

    // An unselected bag slot, the off-hand and a live recipe on the grid: two purchases take the bag's, then
    // the off-hand's; the grid and its result are untouched through both.
    let mut s = seat_at(cell);
    s.inventory.set_slot(5, Some(paper(1)));
    s.offhand = Some(paper(1));
    s.crafting_ui.grid[0][1] = Some(iron());
    s.crafting_ui.grid[1][1] = Some(paper(1));
    s.crafting_ui.update_result();
    let (grid, result) = (s.crafting_ui.grid.clone(), s.crafting_ui.result.clone());
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.inventory.slot(5).cloned(), s.offhand.clone()), (None, Some(paper(1))), "the bag pays first");
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!(s.offhand, None, "then the off-hand");
    assert_eq!((s.crafting_ui.grid.clone(), s.crafting_ui.result.clone()), (grid, result), "the grid untouched");
    assert_eq!(plans(&s), vec![handed(&award), handed(&award)], "two copies");

    // A restored zero-count stack in the selected slot and nothing else: no paper.
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(0)));
    let before = window(&s);
    let (q, got) = buy(&mut h, &mut s, cell);
    assert_eq!((q.blocked, got), (Some(CopyRefusal::NoPaper), Err(CopyRefusal::NoPaper)), "a zero stack is not paper");
    assert_eq!(CopyRefusal::NoPaper.words(), "You need Blueprint Paper");
    assert_eq!(window(&s), before, "nothing taken");
    // With one real sheet in the off-hand as well, that sheet is taken.
    s.offhand = Some(paper(1));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.inventory.slot(0).cloned(), s.offhand.clone()), (Some(paper(0)), None), "the off-hand's sheet");

    // A zero-count stack in the off-hand and one real sheet on the grid: the grid's sheet, its result
    // recomputed, the off-hand left as it was.
    let mut s = seat_at(cell);
    s.offhand = Some(paper(0));
    s.crafting_ui.grid[0][1] = Some(iron());
    s.crafting_ui.grid[1][1] = Some(paper(1));
    s.crafting_ui.update_result();
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.offhand.clone(), s.crafting_ui.grid[1][1].clone(), s.crafting_ui.result.clone()), (Some(paper(0)), None, None));

    // Selected slot 0 holds no paper; two sheets each in slots 2 and 10: ascending slot order.
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 5)));
    s.inventory.set_slot(2, Some(paper(2)));
    s.inventory.set_slot(10, Some(paper(2)));
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()));
    assert_eq!((s.inventory.slot(2).cloned(), s.inventory.slot(10).cloned()), (Some(paper(1)), Some(paper(2))));
    assert_one_copy(&s, &award, "ascending");
}

#[test]
fn a_full_bag_whose_only_paper_is_one_sheet_still_has_no_room() {
    let _root = WorldsRootGuard::new("f3a-full-bag");
    let (mut h, cell, award) = paid_plaque("Full bag");
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(1)));
    for i in 1..36 {
        s.inventory.set_slot(i, Some(ItemStack::new_block(block::STONE, 64)));
    }
    let before = window(&s);
    let q = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap();
    assert_eq!(q.blocked, Some(CopyRefusal::NoRoom), "the quote reads 'Make room for the Plan first'");
    assert_eq!(CopyRefusal::NoRoom.words(), "Make room for the Plan first");
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, q.shown()), Err(CopyRefusal::NoRoom));
    assert_eq!(window(&s), before, "the sheet stays");
    assert!(crate::plan_store::resolve(marker(&award)).is_none(), "room is judged before anything is stored");
}

/// F3b (the session's ask), as review finding 5 left it — `quote` makes the press's own body check: a kept
/// body that the press would refuse (damaged bytes, or a body whose marker is not its own) shows the "not
/// kept" line, never a live button, and the quote drops it as the press would (`drop_body`). A sound body is
/// inflated by the first quote only, while its stored entry is unchanged.
#[test]
fn a_kept_body_the_press_would_refuse_is_quoted_not_kept() {
    use crate::plan_keep::InflateForTest;
    let _root = WorldsRootGuard::new("f3b-spoiled-quote");
    let (mut h, cell, award) = paid_plaque("Spoiled quote");
    let m = marker(&award);
    let mut s = seat_at(cell);
    s.inventory.set_slot(4, Some(paper(2)));
    let count = InflateForTest::set(u64::MAX);
    assert!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).is_ok(), "a sound body: the button");
    for _ in 0..5 {
        assert!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).is_ok());
    }
    assert_eq!(InflateForTest::inflations(), 1, "six quotes of an unchanged entry inflate it once");
    drop(count);
    let sound = h.server.world.plan_keep.stored(&m).unwrap().to_vec();
    // Damaged bytes, then a sound body of another design stored under this marker.
    let other = plaque(&mut h, &design("Other", 5), (cell.0 + 24, cell.1, cell.2));
    assert_ne!(marker(&other), m);
    let other_bytes = h.server.world.plan_keep.stored(&marker(&other)).unwrap().to_vec();
    for spoiled in [vec![1u8, 2, 3], other_bytes] {
        h.server.world.plan_keep.store_raw(m, spoiled.clone().into_boxed_slice());
        let before = window(&s);
        assert_eq!(quote_of(&mut h, &mut s, PlayMode::Survival, cell), Err(CopyRefusal::NotKept), "the not-kept line");
        assert!(h.server.world.plan_keep.stored(&m).is_none(), "the quote drops the spoiled body");
        assert_eq!(h.server.world.plan_keep.binding(cell), None, "and its binding");
        assert_eq!(window(&s), before, "and takes nothing");
        h.server.world.plan_keep.store_raw(m, sound.clone().into_boxed_slice());
        h.server.world.plan_keep.bind_raw(cell, crate::plan_keep::PlaquePlan { marker: m, generated: false });
        assert!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).is_ok());
    }
}

/// Review of S6a, finding 4 — no lineage row, no sale: a standing plaque whose binding survives but whose
/// `architect_plaques` row is gone (a finished build, its row lost) is quoted "not kept", and a press there
/// takes nothing, under the shown marker and with paper to pay.
#[test]
fn a_finished_plaque_with_no_lineage_row_offers_no_copy() {
    let _root = WorldsRootGuard::new("f4-no-row");
    let (mut h, cell, award) = paid_plaque("No row");
    let mut s = seat_at(cell);
    s.inventory.set_slot(4, Some(paper(2)));
    h.server.world.architect_plaques.remove(&cell);
    assert_eq!(h.server.world.plan_keep.binding(cell).map(|b| b.marker), Some(marker(&award)), "the binding survives");
    assert_eq!(quote_of(&mut h, &mut s, PlayMode::Survival, cell), Err(CopyRefusal::NotKept), "the not-kept line");
    let before = window(&s);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, Shown { marker: marker(&award), mark: None, free: false }), Err(CopyRefusal::NotKept));
    assert_eq!(window(&s), before, "nothing taken");
}

#[test]
fn a_copy_changes_nothing_unless_every_check_passes() {
    let _root = WorldsRootGuard::new("f3a-changes-nothing");
    let (mut h, cell, award) = paid_plaque("Never held");
    let fresh = || {
        let mut s = seat_at(cell);
        s.inventory.set_slot(4, Some(paper(2)));
        s
    };
    let shown = Shown { marker: marker(&award), mark: None, free: false };
    let refused = |h: &mut TestHost, s: &mut PlayerSlot, mode: PlayMode, shown: Shown, want: CopyRefusal| {
        let before = window(s);
        assert_eq!(press(h, s, mode, cell, shown), Err(want), "{want:?}");
        assert_eq!(window(s), before, "{want:?}: the whole window is as it was");
        assert!(crate::plan_store::resolve(marker(&award)).is_none(), "{want:?}: nothing stored");
    };

    // Dead and Spectator: silent.
    let mut s = fresh();
    s.combat.dead = true;
    refused(&mut h, &mut s, PlayMode::Survival, shown, CopyRefusal::NotNow);
    assert_eq!(CopyRefusal::NotNow.words(), "");
    refused(&mut h, &mut fresh(), PlayMode::Spectator, shown, CopyRefusal::NotNow);
    // Out of reach.
    let mut s = fresh();
    stand(&mut s, centre(cell) + Vec3::new(0.0, 0.0, 9.0), cell);
    refused(&mut h, &mut s, PlayMode::Survival, shown, CopyRefusal::OutOfReach);
    // Another design shown.
    refused(&mut h, &mut fresh(), PlayMode::Survival, Shown { marker: [7; 32], mark: None, free: false }, CopyRefusal::LookAgain);
    // No room, after the quote was drawn.
    let mut s = fresh();
    for i in (0..36).filter(|&i| i != 4) {
        s.inventory.set_slot(i, Some(ItemStack::new_block(block::STONE, 64)));
    }
    assert_eq!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().blocked, Some(CopyRefusal::NoRoom));
    refused(&mut h, &mut s, PlayMode::Survival, shown, CopyRefusal::NoRoom);
    // No paper, after the quote was drawn.
    let mut s = seat_at(cell);
    assert_eq!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().blocked, Some(CopyRefusal::NoPaper));
    refused(&mut h, &mut s, PlayMode::Survival, shown, CopyRefusal::NoPaper);
    // Asleep.
    h.server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Asleep);
    refused(&mut h, &mut fresh(), PlayMode::Survival, shown, CopyRefusal::Asleep);
    h.server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Keeps);
    // Not kept: the binding gone.
    crate::plan_keep::unbind(&mut h.server.world, cell);
    refused(&mut h, &mut fresh(), PlayMode::Survival, shown, CopyRefusal::NotKept);
    // Not that block: the cell is stone now.
    h.set_block(cell.0, cell.1, cell.2, block::STONE);
    refused(&mut h, &mut fresh(), PlayMode::Survival, shown, CopyRefusal::NotThatBlock);
}

#[test]
fn a_copy_whose_store_write_fails_takes_nothing_and_the_retry_takes_one_paper_for_one_plan() {
    let _root = WorldsRootGuard::new("f3a-store-fails");
    let (mut h, cell, award) = paid_plaque("Store fails");
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(2)));
    let before = window(&s);
    let root = crate::plan_store::root_for_test();
    std::fs::create_dir_all(&root).unwrap();
    let fault = crate::fsync::tests::fail_directory_on_match(&root, 1);
    let (_, got) = buy(&mut h, &mut s, cell);
    assert!(fault.failures() >= 1, "the store's write reached the failing sync");
    assert_eq!(got, Err(CopyRefusal::NotSaved));
    assert_eq!(CopyRefusal::NotSaved.words(), "The Plan could not be saved on this computer.");
    assert_eq!(window(&s), before, "nothing taken");
    drop(fault);
    assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()), "the retry");
    assert_eq!(s.inventory.slot(0).cloned(), Some(paper(1)), "one paper");
    assert_one_copy(&s, &award, "the retry");
    let copy = handed(&award);
    assert_eq!(crate::plan_store::resolve(marker(&copy)).as_ref(), Some(&copy), "stored");
    // A host's personal save with a bound personal record goes through (review of S6a, finding 11 row 3): the
    // seat bound as `prepare_local_gameplay` binds a hosting seat, its Plans remembered by the save's own
    // preflight, the record staged into a real `world.dat` encoding, read back, selected and installed as a
    // reload does: the copy comes back whole, through the record's marker and the Plan store.
    let (scope, key) = ([41; 16], [43; 32]);
    s.personal_binding = Some(crate::progression::GameplayBinding::WorldLocal { scope, player: crate::progression::WorldPlayer::Npub(key) });
    crate::handover::live::capture::remember_local0_plans(&s).expect("the host's save preflight");
    let staged = crate::save::build_world_save(&crate::world::World::new(), std::slice::from_ref(&s), 42, &[], &[], None, None)
        .expect("the host's save stages its bound record");
    let bytes = crate::save_format::encode_world_save(&staged).expect("encodes");
    let back = crate::save::read_world_save(&bytes).expect("reads back");
    let record = back.local_personal.as_ref().expect("the bound seat's record");
    let selected = crate::gameplay_attachment::selected_world_local(record, Some(scope), Some(key), Some(0)).expect("selected");
    let held = selected.window().expect("its window").inv;
    let in_record: Vec<_> = (0..36).filter_map(|i| held.slot(i)).filter_map(|st| match &st.item { Item::Plan(p) => Some((**p).clone()), _ => None }).collect();
    assert!(in_record.len() == 1 && in_record[0].marker == Some(marker(&copy)), "the record holds the copy as its marker: {in_record:?}");
    let mut reopened = PlayerSlot::new(0, Vec3::ZERO, 1.0);
    crate::handover::live::personal_adapter::install(&selected, &mut reopened).expect("the record reopens");
    assert_one_copy(&reopened, &award, "the reopened record");
    assert_eq!(reopened.inventory.slot(0).cloned(), Some(paper(1)), "and the paper left");
}

#[test]
fn a_seat_that_died_or_stepped_out_of_reach_or_lost_the_plaque_since_it_opened_the_window_takes_nothing() {
    let _root = WorldsRootGuard::new("f3a-since-it-opened");
    let (mut h, cell, award) = paid_plaque("Since it opened");
    let fresh = |h: &mut TestHost| {
        let mut s = seat_at(cell);
        s.inventory.set_slot(0, Some(paper(1)));
        let q = quote_of(h, &mut s, PlayMode::Survival, cell).unwrap();
        assert_eq!(q.blocked, None, "the window opened with the button live");
        (s, q.shown())
    };
    let check = |h: &mut TestHost, s: &mut PlayerSlot, shown: Shown, want: CopyRefusal, what: &str| {
        let before = window(s);
        assert_eq!(press(h, s, PlayMode::Survival, cell, shown), Err(want), "{what}");
        assert_eq!(window(s), before, "{what}: nothing taken");
    };
    let (mut s, shown) = fresh(&mut h);
    s.combat.dead = true;
    check(&mut h, &mut s, shown, CopyRefusal::NotNow, "died");
    let (mut s, shown) = fresh(&mut h);
    stand(&mut s, centre(cell) + Vec3::new(0.0, 0.0, 6.0), cell);
    check(&mut h, &mut s, shown, CopyRefusal::OutOfReach, "stepped back to 6 blocks");
    // Turned away (the ray is cast along the seat's own view, not at the stored cell).
    let (mut s, shown) = fresh(&mut h);
    s.camera.yaw += std::f32::consts::FRAC_PI_2;
    check(&mut h, &mut s, shown, CopyRefusal::OutOfReach, "turned away");
    // A wall put between the seat and the plaque.
    let (mut s, shown) = fresh(&mut h);
    h.set_block(cell.0, cell.1, cell.2 + 1, block::STONE);
    check(&mut h, &mut s, shown, CopyRefusal::OutOfReach, "a wall in the way");
    h.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown), Ok(()), "the wall removed: the same press buys");
    assert_one_copy(&s, &award, "after the wall");
    // The plaque broken: the ray reaches the cell, and it is not a plaque.
    let (mut s, shown) = fresh(&mut h);
    h.set_block(cell.0, cell.1, cell.2, block::AIR);
    check(&mut h, &mut s, shown, CopyRefusal::NotThatBlock, "the plaque gone");
}

/// Not plan-named: the reach is the targeting ray with what the seat holds (decision 7), the leg the local
/// GPU test `a_seat_holding_a_reach_claw_copies_from_the_plaque_it_could_open_and_not_after_putting_the_claw_away`
/// drives through the window. A plaque face 6.75 blocks off, its centre 7.25: a check on the distance to the
/// centre would refuse the claw.
#[test]
fn the_reach_is_the_seats_targeting_ray_with_what_it_holds() {
    let _root = WorldsRootGuard::new("f3a-reach-claw");
    let (mut h, cell, award) = paid_plaque("Reach claw");
    let mut s = seat_at(cell);
    stand(&mut s, centre(cell) + Vec3::new(0.0, 0.0, 7.25), cell);
    s.inventory.set_slot(0, Some(ItemStack::new_material(MaterialId::ReachClaw, 1)));
    s.inventory.set_slot(1, Some(paper(2)));
    let shown = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().shown();
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown), Ok(()), "the claw reaches the face");
    assert_eq!(plans(&s), vec![handed(&award)]);
    s.hotbar_slot = 2;
    let before = window(&s);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown), Err(CopyRefusal::OutOfReach), "the claw put away");
    assert_eq!(window(&s), before);
}

/// Not plan-named: `LookAgain` (decision 9). The window-driven legs are F3b's
/// `a_seat_shown_one_design_is_not_sold_another_built_over_the_plaque_before_the_press` and
/// `a_seat_shown_free_here_is_not_charged_when_wood_stops_being_free_before_the_press`.
#[test]
fn a_press_under_another_design_or_a_risen_price_takes_nothing_and_the_next_press_buys() {
    let _root = WorldsRootGuard::new("f3a-look-again");
    let (mut h, cell, _a) = paid_plaque("Design A");
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(3)));
    let shown_a = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().shown();
    // Design B is installed over the plaque at the same price while the window shows A.
    let b = washed(&design("Design B", 2));
    crate::plan_keep::install_built(&mut h.server.world, cell, &design("Design B", 2));
    assert_ne!(marker(&b), shown_a.marker);
    let before = window(&s);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown_a), Err(CopyRefusal::LookAgain));
    assert_eq!(CopyRefusal::LookAgain.words(), "This changed while you were looking. Look again.");
    assert_eq!(window(&s), before, "nothing taken");
    let (q, got) = buy(&mut h, &mut s, cell);
    assert_eq!((q.marker, got), (marker(&b), Ok(())), "the next press, under what is shown, buys B");
    assert_eq!(plans(&s), vec![handed(&b)]);
    // Shown "Free here", and the price is one paper at the press.
    h.server.world.places.creative = true;
    let free = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap();
    assert_eq!(free.price_line(), FREE_HERE);
    h.server.world.places.creative = false;
    let before = window(&s);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, free.shown()), Err(CopyRefusal::LookAgain));
    assert_eq!(window(&s), before, "not charged");
    let (q, got) = buy(&mut h, &mut s, cell);
    assert_eq!((q.price_line(), got), (crate::plan_copy::COSTS_ONE_PAPER, Ok(())));
    assert_eq!(s.inventory.slot(0).cloned(), Some(paper(1)), "the next press pays one (B, then this)");
}

#[test]
fn a_seat_shown_one_paper_takes_the_copy_free_at_the_first_press_when_the_price_has_fallen() {
    let _root = WorldsRootGuard::new("f3a-price-fell");
    let (mut h, cell, award) = paid_plaque("Price fell");
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(1)));
    let shown = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().shown();
    assert!(!shown.free);
    h.server.world.places.creative = true;
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown), Ok(()), "no refusal");
    assert_eq!(s.inventory.slot(0).cloned(), Some(paper(1)), "no debit");
    assert_eq!(plans(&s), vec![handed(&award)]);
}

fn web(s: &mut PlayerSlot, index: usize) -> Seat<'_> {
    Seat { slot: s, index, mode: PlayMode::Survival, web: true }
}

#[test]
fn a_second_seat_in_the_web_build_is_not_offered_a_copy() {
    let _root = WorldsRootGuard::new("f3a-web-seat");
    assert_eq!(crate::plan_copy::FIRST_PLAYER_ONLY, "The first player takes copies in the browser.");
    let mut native = PlayerSlot::new(1, Vec3::ZERO, 1.0);
    assert!(!Seat::local(&mut native, 1, PlayMode::Survival).web, "a native build's seat");
    for seat in 0..4 {
        assert!(offered(seat, false), "native: seat {seat}");
        assert_eq!(offered(seat, true), seat == 0, "web: seat {seat}");
    }
    let (mut h, cell, award) = paid_plaque("Web seat");
    let registry = crate::block::BlockRegistry::new();
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(2)));
    let shown = Shown { marker: marker(&award), mark: None, free: false };
    let before = window(&s);
    assert_eq!(quote(&mut h.server.world, &web(&mut s, 1), cell), Err(CopyRefusal::NotNow), "no button");
    let got = take_local(&mut h.server.world, &registry, web(&mut s, 1), cell, shown);
    assert_eq!(got, Err(CopyRefusal::NotNow), "the refusal is in the action");
    assert_eq!(window(&s), before, "with paper, room and a bound plaque in reach, nothing taken");
    assert_eq!(take_local(&mut h.server.world, &registry, web(&mut s, 0), cell, shown), Ok(()), "the first seat");
    assert_eq!(plans(&s), vec![handed(&award)]);
}

/// The window's "no button" for a Spectator is F3b's to draw; here the quote offers none and the action refuses.
#[test]
fn a_spectator_sees_the_lineage_and_cannot_take_a_copy_and_an_adventure_seat_can() {
    let _root = WorldsRootGuard::new("f3a-spectator");
    let (mut h, cell, award) = paid_plaque("Spectator");
    h.server.world.places.creative = true; // a free place
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(2)));
    let before = window(&s);
    assert_eq!(quote_of(&mut h, &mut s, PlayMode::Spectator, cell), Err(CopyRefusal::NotNow), "no button");
    let shown = Shown { marker: marker(&award), mark: None, free: true };
    assert_eq!(press(&mut h, &mut s, PlayMode::Spectator, cell, shown), Err(CopyRefusal::NotNow));
    assert_eq!(window(&s), before, "the Spectator's inventory as it was");
    h.server.world.places.creative = false;
    let q = quote_of(&mut h, &mut s, PlayMode::Adventure, cell).unwrap();
    assert_eq!(press(&mut h, &mut s, PlayMode::Adventure, cell, q.shown()), Ok(()), "Adventure takes one");
    assert_eq!((plans(&s), s.inventory.slot(0).cloned()), (vec![handed(&award)], Some(paper(1))));
}

/// The rule legs: a copy from a Master-built and a Licence-built player plaque and from a village plaque
/// generated after the keep is never a Master, a vendor in Master mode refuses it, it is no Save As parent,
/// and it builds. The capture dialog's swap before Confirm (decision 1's recheck) and the old village plaque
/// bound by the migration are listed for F3b in the step notes.
#[test]
fn a_copy_is_not_a_master() {
    let _root = WorldsRootGuard::new("f3a-not-a-master");
    let mut h = host();
    let master = design("A Master", 3);
    assert!(master.is_master);
    let mut licence = design("A Licence", 4);
    licence.is_master = false;
    let mut copies = Vec::new();
    for (i, plan) in [master, licence].iter().enumerate() {
        let at = (8 + 12 * i as i32, Y, 8);
        clear(&mut h, (at.0 - 2, at.1, at.2 - 2), (at.0 + 6, at.1 + 6, at.2 + 6));
        let cell = build(&mut h, plan, at);
        let mut s = seat_at(cell);
        clear(&mut h, (cell.0, cell.1, cell.2 + 1), (cell.0, cell.1, cell.2 + 3));
        s.inventory.set_slot(0, Some(paper(1)));
        assert_eq!(buy(&mut h, &mut s, cell).1, Ok(()), "a copy from {}", plan.name);
        copies.extend(plans(&s));
    }
    let (_bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    let vcell = village[0];
    let mut s = PlayerSlot::new(0, Vec3::ZERO, 1.0);
    // Stand right in front of the plaque's open face (whichever side is air), looking at it.
    let open = [(0, 0, 1), (0, 0, -1), (1, 0, 0), (-1, 0, 0), (0, 1, 0)]
        .into_iter()
        .find(|d: &Cell| h.get_block(vcell.0 + d.0, vcell.1 + d.1, vcell.2 + d.2) == block::AIR)
        .expect("an open face");
    stand(&mut s, centre(vcell) + Vec3::new(open.0 as f32, open.1 as f32, open.2 as f32) * 0.9, vcell);
    s.inventory.set_slot(0, Some(paper(1)));
    assert_eq!(buy(&mut h, &mut s, vcell).1, Ok(()), "a copy from a village plaque");
    copies.extend(plans(&s));
    assert_eq!(copies.len(), 3);
    for (i, copy) in copies.iter().enumerate() {
        assert!(!copy.is_master, "copy {i} is never a Master");
        assert!(!crate::vendor::plan_listing_allowed(crate::vendor::VendorMode::SellPlanMaster, copy), "copy {i}: Master mode refuses it");
        assert!(crate::plan::detect_parent(copy, [(0, copy)]).is_none(), "copy {i}: no Save As parent");
        let at = (60 + 12 * i as i32, Y, 40);
        clear(&mut h, (at.0 - 2, at.1, at.2 - 2), (at.0 + 12, at.1 + 12, at.2 + 12));
        started_and_built(&mut h, copy, at, &format!("copy {i}"));
    }
}

/// A build of `plan` at `at` started the way a seat's Auto start is (`plan::start_admitted_build`, what
/// `GameState::choose_auto_build` calls: the keep's admission, then the placement check and the quote), in
/// Creative, and finished by the real machine step: a normal start, not an anchor put in by hand (review of
/// S6a, finding 11 row 6). Asserts the start is admitted and the build leaves its plaque.
fn started_and_built(h: &mut TestHost, plan: &PlanData, at: Cell, what: &str) {
    for x in 0..i32::from(plan.width) {
        for z in 0..i32::from(plan.depth) {
            h.set_block(at.0 + x, at.1, at.2 + z, block::STONE);
        }
    }
    let quoted = crate::plan::quote_rows(&crate::places::paid_cells(&h.server.world, plan, at, 0));
    let registry = block::BlockRegistry::new();
    let mut bag = crate::inventory::Inventory::new();
    let (world, ecs) = (&mut h.server.world, &h.server.ecs);
    let started = crate::plan::start_admitted_build(world, ecs, &registry, "creative", plan.clone(), 0, at, &mut bag, &[(1000, 1000, 1000)], &quoted);
    assert_eq!(started, Ok(at), "{what}: a normal start admits it");
    for _ in 0..5000 {
        if !h.server.world.construction_anchors.contains_key(&at) {
            break;
        }
        h.tick(4);
    }
    assert!(!h.server.world.construction_anchors.contains_key(&at), "{what}: the build finished");
    assert!(super::plan_keep::plaque_of(&h.server.world, plan, at).is_some(), "{what}: and left its plaque");
}

// ── Price ────────────────────────────────────────────────────────────

/// The Place edge along +x from the Hearth on row `z`: the last free column and the first that is not.
fn edge(h: &TestHost, z: i32) -> (i32, i32) {
    let x_in = (44..400).take_while(|&x| crate::places::copy_is_free(&h.server.world, x, z)).last().expect("free at the Hearth");
    (x_in, x_in + 1)
}

/// A Survival seat with `n` paper at `eye` buys at `cell`: (the quote's freeness, the paper taken).
fn priced(h: &mut TestHost, cell: Cell, eye: Vec3, n: u8) -> (bool, u32) {
    let mut s = PlayerSlot::new(0, Vec3::ZERO, 1.0);
    stand(&mut s, eye, cell);
    s.inventory.set_slot(0, Some(paper(n)));
    let (q, got) = buy(h, &mut s, cell);
    assert_eq!(got, Ok(()), "bought at {cell:?}");
    assert_eq!(plans(&s).len(), 1);
    (q.free, u32::from(n) - paper_held(&s))
}

#[test]
fn a_copy_is_priced_at_the_plaques_cell_not_the_takers() {
    let _root = WorldsRootGuard::new("f3a-across-the-edge");
    let mut h = free_world();
    let z = 44;
    let (x_in, x_out) = edge(&h, z);
    // The plaque inside, the taker outside the free area, across the edge.
    let inside = (x_in, Y, z);
    plaque(&mut h, &design("Inside", 2), inside);
    let eye = centre(inside) + Vec3::new(3.0, 0.0, 0.0);
    assert!(!crate::places::copy_is_free(&h.server.world, eye.x.floor() as i32, z), "the taker stands where nothing is free");
    assert_eq!(priced(&mut h, inside, eye, 2), (true, 0), "free at the plaque's cell: the quote and the debit agree");
    // The plaque outside, the taker inside (higher up, so the first plaque is not on its line).
    let outside = (x_out, Y + 6, z);
    plaque(&mut h, &design("Outside", 2), outside);
    let eye = centre(outside) - Vec3::new(3.0, 0.0, 0.0);
    assert!(crate::places::copy_is_free(&h.server.world, eye.x.floor() as i32, z), "the taker stands where Wood is free");
    assert_eq!(priced(&mut h, outside, eye, 2), (false, 1), "one paper at the plaque's cell");
}

#[test]
fn a_copy_is_free_where_wood_is_free_and_costs_one_outside() {
    let _root = WorldsRootGuard::new("f3a-free-wood");
    let mut h = free_world();
    let inside = (42, Y, 42);
    plaque(&mut h, &design("Free inside", 2), inside);
    assert_eq!(priced(&mut h, inside, centre(inside) + Vec3::Z * 3.0, 1), (true, 0));
    let outside = (4000, Y, 4000);
    plaque(&mut h, &design("Paid outside", 2), outside);
    assert_eq!(priced(&mut h, outside, centre(outside) + Vec3::Z * 3.0, 1), (false, 1));
}

#[test]
fn a_copy_costs_one_where_stone_is_free_and_wood_is_not() {
    let _root = WorldsRootGuard::new("f3a-stone-not-wood");
    let mut h = free_world();
    let p = h.server.world.places.places.get_mut(&key()).unwrap();
    p.rungs[crate::places::state::Rung::Wood.index()] = RungState { progress: 0, plentiful: false };
    let inside = (42, Y, 42);
    plaque(&mut h, &design("Stone free", 2), inside);
    assert!(crate::places::free_here(&h.server.world, inside, block::STONE), "Stone is still free there");
    assert_eq!(priced(&mut h, inside, centre(inside) + Vec3::Z * 3.0, 1), (false, 1));
}

#[test]
fn a_copy_costs_one_at_a_plaque_whose_places_hearth_has_been_broken() {
    let _root = WorldsRootGuard::new("f3a-hearth-broken");
    // A founded Place that qualified for free Wood: its Hearth broken while the plaque stands.
    let mut h = free_world();
    let inside = (42, Y, 42);
    plaque(&mut h, &design("Founded", 2), inside);
    break_hearth(&mut h.server.world, (44, 64, 44), Some(&FOUNDER), true).expect("broken");
    assert!(h.server.world.places.places.get(&key()).is_none_or(|p| p.removed()), "removed, its record not yet expired");
    assert_eq!(priced(&mut h, inside, centre(inside) + Vec3::Z * 3.0, 1), (false, 1));

    // A qualifying village: its Hearth broken with Life, the Wood rung and the plaque held. A village stands
    // without its Hearth, so a copy is still free.
    let mut h = places_host(2);
    super::places::lived_days(&mut h.server.world, 4);
    h.server.world.village_anchors.insert((0, 0), [100, 64, 100]);
    assert_eq!(h.server.world.make_village_places(), 1);
    let v = PlaceKey::new(6, 6);
    place_hearth(&mut h.server.world, (110, 64, 90), &FOUNDER).expect("the village's Hearth");
    {
        let p = h.server.world.places.places.get_mut(&v).unwrap();
        p.life_known = true;
        p.life = 1000;
        for r in 0..4 {
            p.rungs[r] = RungState { progress: FULL, plentiful: true };
        }
    }
    let cell = (100, Y, 100);
    plaque(&mut h, &design("Village", 2), cell);
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(1)));
    assert_eq!(quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().price_line(), FREE_HERE, "before");
    // Broken as Creative: a Survival break is refused by the intended Hearth break rule
    // (`places::standing::break_rule`: only a Wild or Camp place, by its founder or a member of three lived
    // days); Creative bypasses it.
    break_hearth(&mut h.server.world, (110, 64, 90), Some(&FOUNDER), true).expect("broken");
    let p = &h.server.world.places.places[&v];
    assert!(!p.removed() && p.hearth.is_none() && p.alive(), "the village stands without its Hearth");
    let (q, got) = buy(&mut h, &mut s, cell);
    assert_eq!((q.price_line(), got), (FREE_HERE, Ok(())));
    assert_eq!(s.inventory.slot(0).cloned(), Some(paper(1)), "the paper stack untouched");
    assert_eq!(plans(&s).len(), 1, "a copy awarded");
}

#[test]
fn a_copy_costs_one_in_a_place_that_has_gone_quiet_with_wood_still_plentiful() {
    let _root = WorldsRootGuard::new("f3a-gone-quiet");
    let mut h = free_world();
    let inside = (42, Y, 42);
    plaque(&mut h, &design("Quiet", 2), inside);
    h.server.world.places.places.get_mut(&key()).unwrap().life = 100;
    assert!(h.server.world.places.places[&key()].rungs[crate::places::state::Rung::Wood.index()].is_plentiful());
    assert_eq!(priced(&mut h, inside, centre(inside) + Vec3::Z * 3.0, 1), (false, 1));
    rungs(&mut h, true);
    assert_eq!(priced(&mut h, inside, centre(inside) + Vec3::Z * 3.0, 1), (true, 0), "the control: alive again");
}

#[test]
fn a_copy_in_a_survival_world_costs_one_at_pace_zero_and_under_no_lend() {
    let _root = WorldsRootGuard::new("f3a-pace-zero");
    let mut h = free_world();
    let inside = (42, Y, 42);
    plaque(&mut h, &design("Pace", 2), inside);
    let eye = centre(inside) + Vec3::Z * 3.0;
    h.server.world.pace = 0;
    assert_eq!(priced(&mut h, inside, eye, 1), (false, 1), "pace 0");
    h.server.world.pace = 2;
    let _flag = crate::hosted_server::NoLendForTest::on();
    assert_eq!(priced(&mut h, inside, eye, 1), (false, 1), "--no-lend");
}

#[test]
fn a_copy_is_free_in_a_creative_world_at_any_pace_and_under_no_lend() {
    let _root = WorldsRootGuard::new("f3a-creative");
    let mut h = free_world();
    h.server.world.places.creative = true;
    let outside = (4000, Y, 4000);
    plaque(&mut h, &design("Creative", 2), outside);
    let eye = centre(outside) + Vec3::Z * 3.0;
    for pace in [0, 1, 2] {
        h.server.world.pace = pace;
        assert_eq!(priced(&mut h, outside, eye, 1), (true, 0), "pace {pace}");
    }
    let _flag = crate::hosted_server::NoLendForTest::on();
    assert_eq!(priced(&mut h, outside, eye, 1), (true, 0), "--no-lend");
}

// ── Licence (decision 11) ────────────────────────────────────────────

/// An existing body keeps its licence bytes and its marker: the markers of a Plan carrying each licence and of
/// every bundled Plan, pinned at the commit before the licence was removed from every window and rule.
#[test]
fn an_existing_plans_marker_is_unchanged() {
    use crate::plan::PlanLicense;
    let mut got = Vec::new();
    for lic in [PlanLicense::AllRightsReserved, PlanLicense::CC0, PlanLicense::Ccbysa, PlanLicense::Ccbynd] {
        let mut p = PlanData::debug_3x3_stone();
        p.license = lic;
        got.push(hex::encode(marker(&p)));
    }
    let mut bundled = sha2::Sha256::default();
    for e in crate::plan_registry::PlanRegistry::bundled().entries() {
        sha2::Digest::update(&mut bundled, marker(&e.plan));
    }
    got.push(hex::encode(sha2::Digest::finalize(bundled)));
    assert_eq!(
        got.join(" "),
        "db0633762583edb7f173f6376bc9d433820794c588d0eff9942889aa3f7b2340 aba36d522f1175c2fa7a6f20b503bc44f2e7c2f1d7f0184105f1b65aa8915a7f \
         f6a4d7518b85bd4b6d38a62c8cf1840e5fc065c07aa2ef42349dba920deedcd7 d893288095e8e7e276e2ef5c62eea9779a7c040fde892ee4c9187d9d5df503d4 \
         3fa42ca572a65b214d800db438b1d3c7ce7be8e16fc9c62652ddaf4189c567e5"
    );
}

/// Review of S6a, finding 5 — two plaques share one kept body, spoiled in the running world. Each is opened by its
/// window only (the quote the window draws, no press): each reads "not kept", and the first quote drops the
/// body with both bindings, as a press would. After a save and a reopen neither is bound and the body is
/// gone, so the keep's share no longer counts it.
#[test]
fn two_plaques_sharing_a_damaged_body_opened_by_window_only_are_both_unbound_after_a_reopen() {
    use super::plan_keep_save::{fresh, reopen, saved};
    let _root = WorldsRootGuard::new("f4-shared-damage");
    let shared = design("Shared Damage", 3);
    let m = marker(&washed(&shared));
    let mut h = fresh("dmg");
    let cells = [build(&mut h, &shared, (6, 64, 6)), build(&mut h, &shared, (20, 64, 6))];
    h.server.try_save().unwrap();
    drop(h);
    // Spoiled in the running world (the open washes a body spoiled in the save, review 2 of S6a: the
    // world-open test covers that).
    let mut back = reopen("dmg");
    for c in cells {
        assert_eq!(back.server.world.plan_keep.binding(c).map(|b| b.marker), Some(m), "{c:?}: bound as saved");
    }
    back.server.world.plan_keep.store_raw(m, vec![1u8, 2, 3].into_boxed_slice());
    for c in cells {
        let mut seat = seat_facing(&back.server.world, c);
        let got = quote(&mut back.server.world, &Seat { slot: &mut seat, index: 0, mode: PlayMode::Survival, web: false }, c);
        assert_eq!(got, Err(CopyRefusal::NotKept), "{c:?}: the window's not-kept line");
    }
    back.server.try_save().unwrap();
    drop(back);
    let mut again = reopen("dmg");
    for c in cells {
        assert_eq!(again.server.world.plan_keep.binding(c), None, "{c:?}: unbound after a reopen");
        assert_eq!(crate::plan_copy::body_for(&mut again.server.world, c), Err(CopyRefusal::NotKept));
    }
    assert!(again.server.world.plan_keep.stored(&m).is_none(), "the body is gone: the share is freed");
    assert!(saved("dmg").plan_keep.unwrap().bodies.iter().all(|b| b.marker != m), "and the save holds none of it");
}

// ── S11b (S11-03, S11-15) ────────────────────────────────────────────

/// S11b, S11-03 — a plaque copy carries no hash of the title its design was captured under: the copy's links
/// are rebuilt from design hashes, so two builds of the same cells under two titles hand out byte-identical
/// copies, and no link of either is the content hash (title included) of the titled original. The copy is
/// what a seat then holds in a chest, a bag or a joiner's window sync, where no plaque row stands beside it.
#[test]
fn a_plaque_copy_of_two_builds_with_different_titles_is_byte_identical() {
    let _root = WorldsRootGuard::new("s11b-title-hash");
    let mut h = host();
    let (secret, plain) = (design("Mia's secret den", 3), design("Plain shed", 3));
    let (c1, c2) = ((8, Y, 8), (8, Y, 24));
    plaque(&mut h, &secret, c1);
    plaque(&mut h, &plain, c2);
    let one = copy_taken(&mut h.server.world, c1, "the secret den's copy");
    let two = copy_taken(&mut h.server.world, c2, "the shed's copy");
    for (copy, titled) in [(&one, &secret), (&two, &plain)] {
        for link in &copy.derivation_chain {
            assert_ne!(link.plan_hash, crate::plan::content_hash(titled), "{}: no link hashes the title", titled.name);
            assert!(!link.plan_name.contains(titled.name.as_str()), "{}: no link names it", titled.name);
        }
    }
    assert_eq!(bincode::serialize(&one).unwrap(), bincode::serialize(&two).unwrap(), "one design, one copy, whatever it was called");
}

/// S11b, S11-15 — the plaque's mark is part of what a press was shown: a mark changed on the plaque's row
/// between the quote and the press asks the seat to look again and takes nothing; the next press, under the
/// quote drawn now, buys.
#[test]
fn a_plaque_mark_changed_between_press_and_release_asks_to_look_again() {
    let _root = WorldsRootGuard::new("s11b-mark-look-again");
    let (mut h, cell, _award) = paid_plaque("Marked shed");
    let mut s = seat_at(cell);
    s.inventory.set_slot(0, Some(paper(3)));
    let shown = quote_of(&mut h, &mut s, PlayMode::Survival, cell).unwrap().shown();
    h.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(crate::plan_mark::MarkKey([0x33; 32]));
    let before = window(&s);
    assert_eq!(press(&mut h, &mut s, PlayMode::Survival, cell, shown), Err(CopyRefusal::LookAgain), "another mark than the one shown");
    assert_eq!(window(&s), before, "nothing taken");
    let (_, got) = buy(&mut h, &mut s, cell);
    assert_eq!((got, plans(&s).len()), (Ok(()), 1), "the next press, under what is shown, buys");
}

/// S11b, ruling R12 (S6a) — a build from a plaque copy counts for the same design as the original plaque, as it
/// did before a copy's chain was rebuilt from design hashes (S11-03): the original plaque's "built" count (read
/// through the window's own key, `plan_keep::plaque_count_key`) rises, the plaque the copy's build leaves reads
/// the same count, the world counts one design, and the copy still carries no link of the titled original.
#[test]
fn a_build_from_a_plaque_copy_counts_for_the_original_plaques_design() {
    let _root = WorldsRootGuard::new("s11b-r12-copy-counts");
    let mut h = host();
    let titled = design("Mia's secret den", 3);
    let at = (8, Y, 8);
    clear(&mut h, (at.0 - 2, at.1, at.2 - 2), (at.0 + 6, at.1 + 6, at.2 + 6));
    let original = build(&mut h, &titled, at);
    let built = |h: &TestHost, cell: Cell| {
        crate::plan_keep::plaque_count_key(&h.server.world, cell).map(|key| h.server.world.plan_builds.counts(&key).built)
    };
    assert_eq!(built(&h, original), Some(1), "the original, built once");
    let copy = copy_taken(&mut h.server.world, original, "the original's copy");
    let title_hash = crate::plan::content_hash(&titled);
    assert!(copy.derivation_chain.iter().all(|l| l.plan_hash != title_hash), "the copy carries no link of the title");
    let there = (60, Y, 40);
    clear(&mut h, (there.0 - 2, there.1, there.2 - 2), (there.0 + 12, there.1 + 12, there.2 + 12));
    started_and_built(&mut h, &copy, there, "the copy");
    assert_eq!(built(&h, original), Some(2), "the copy's build counts for the original plaque's design");
    let second = super::plan_keep::plaque_of(&h.server.world, &copy, there).expect("the copy's plaque");
    assert_eq!(built(&h, second), Some(2), "the plaque the copy's build left reads the same count");
    assert_eq!(h.server.world.plan_builds.ideas_total(), (1, 2), "one design, built twice");
    let kept = h.server.world.plan_keep.binding(second).map(|b| b.marker).expect("the copy's plaque keeps its body");
    let kept = crate::plan_copy::checked(h.server.world.plan_keep.stored(&kept).unwrap(), kept).expect("a sound body");
    assert!(kept.derivation_chain.iter().all(|l| l.plan_hash != title_hash), "nor does the body its plaque keeps");
}

/// S11b G1, S11-03 / R12 — the count follows the design, not which plaques stand: an original and a copy of it
/// built (two builds), then the original plaque broken, the copy's plaque still reads two.
#[test]
fn a_copys_plaque_keeps_the_designs_count_after_the_original_plaque_is_broken() {
    let _root = WorldsRootGuard::new("s11b-g1-count-follows-design");
    let mut h = host();
    let titled = design("Mia's secret den", 3);
    let at = (8, Y, 8);
    clear(&mut h, (at.0 - 2, at.1, at.2 - 2), (at.0 + 6, at.1 + 6, at.2 + 6));
    let original = build(&mut h, &titled, at);
    let copy = copy_taken(&mut h.server.world, original, "the original's copy");
    let there = (60, Y, 40);
    clear(&mut h, (there.0 - 2, there.1, there.2 - 2), (there.0 + 12, there.1 + 12, there.2 + 12));
    started_and_built(&mut h, &copy, there, "the copy");
    let second = super::plan_keep::plaque_of(&h.server.world, &copy, there).expect("the copy's plaque");
    let built = |h: &TestHost, cell: Cell| crate::plan_keep::plaque_counts(&h.server.world, cell).map(|c| c.built);
    assert_eq!((built(&h, original), built(&h, second)), (Some(2), Some(2)), "both plaques read two builds");
    h.set_block(original.0, original.1, original.2, block::AIR);
    assert_eq!(h.server.world.plan_keep.binding(original), None, "the original plaque is gone");
    assert_eq!(built(&h, second), Some(2), "the copy's plaque still reads the design's two builds");
    assert_eq!(h.server.world.plan_builds.ideas_total(), (1, 2), "one design, built twice");
}

/// S11b G3b, S11-03 — an open copy window follows a change of original: a copy's plaque window opened while one
/// titled original of the design stands, that original broken and another original of the same design (another
/// title) built from: the window's cached keys (`plan_keep::cached_count_keys`, as the window keeps them) read
/// what the plaque reads afresh, not the first original's key until the window is reopened.
#[test]
fn an_open_copy_window_follows_a_change_of_original() {
    let _root = WorldsRootGuard::new("s11b-g3b-window-follows");
    let mut h = host();
    let titled = design("Mia's secret den", 3);
    let at = (8, Y, 8);
    clear(&mut h, (at.0 - 2, at.1, at.2 - 2), (at.0 + 6, at.1 + 6, at.2 + 6));
    let original = build(&mut h, &titled, at);
    let copy = copy_taken(&mut h.server.world, original, "the original's copy");
    let there = (60, Y, 40);
    clear(&mut h, (there.0 - 2, there.1, there.2 - 2), (there.0 + 12, there.1 + 12, there.2 + 12));
    started_and_built(&mut h, &copy, there, "the copy");
    let second = super::plan_keep::plaque_of(&h.server.world, &copy, there).expect("the copy's plaque");
    let other = design("Tom's other den", 3);
    assert_eq!(crate::plan_wash::design_hash(&other), crate::plan_wash::design_hash(&titled), "one design, two titles");
    let third = (100, Y, 8);
    clear(&mut h, (third.0 - 2, third.1, third.2 - 2), (third.0 + 6, third.1 + 6, third.2 + 6));
    build(&mut h, &other, third);
    let mut window = None;
    let shown = |h: &TestHost, window: &mut _| {
        crate::plan_keep::counts_under(&h.server.world, &crate::plan_keep::cached_count_keys(window, &h.server.world, second)).map(|c| c.built)
    };
    let afresh = |h: &TestHost| crate::plan_keep::plaque_counts(&h.server.world, second).map(|c| c.built);
    assert_eq!(shown(&h, &mut window), afresh(&h), "the window opens reading what the plaque reads");
    h.set_block(original.0, original.1, original.2, block::AIR);
    assert_eq!(h.server.world.plan_keep.binding(original), None, "the first original's plaque is gone");
    let more = (140, Y, 8);
    clear(&mut h, (more.0 - 2, more.1, more.2 - 2), (more.0 + 6, more.1 + 6, more.2 + 6));
    build(&mut h, &other, more);
    let now = afresh(&h);
    assert!(now > Some(2), "the other original's builds count for the copy's plaque: {now:?}");
    assert_eq!(shown(&h, &mut window), now, "the open window follows the change of original");
}
