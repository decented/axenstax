//! Tier 3 S7 (T §8) — Crews for local seats: the grant at a seat's Auto start, the pace read each beat,
//! the scrubs at every start and removal, the restore filter and its bounds, and the round trips through
//! every writer, a checkpoint and a handover.
//!
//! An Auto start here is the function `GameState::choose_auto_build` calls (`plan::start_admitted_build`
//! with the panel's quote), then the starter key and the grant exactly as it writes them
//! (`authors::set_starter`, `places::crews::grant_after_start`); the real `choose_auto_build`, its panel
//! line and toast are driven by the GPU tests in `test_game_harness/tests/crews.rs`. Beats are the
//! production machine phase on a `TestHost` (`GameServer::tick`, the dedicated server's owned tick, one
//! beat in four ticks), unless a test says otherwise.
//!
//! The Place is `free_provenance`'s: founded at (44, 64, 44) by seat 0 (`AuthorKey::Local(0)`, so seat 0 is
//! its founder and first member), alive, with Food, Wood, Stone and Iron plentiful (Village).

use glam::Vec3;

use super::free_provenance::{free_world, key, rungs};
use super::plan_keep::design;
use crate::authorship::AuthorKey;
use crate::block::{self, BlockRegistry};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::places::crews::{self, CREW_CELLS_PER_BEAT};
use crate::places::state::{Cell, Member, RungState, Stage};
use crate::plan::{self, BuildStartError, PlanData, BLOCKS_PER_BUILD_TICK};
use crate::save::{self, WorldMeta, WorldsRootGuard};
use crate::test_harness::TestHost;
use crate::world::World;

const Y: i32 = 64;
const MEMBER: AuthorKey = AuthorKey::Local(0);
/// Inside the Place's footprint (chunk columns -2 to 6, blocks -32 to 111) and clear of its Hearth.
const AT: Cell = (50, Y - 1, 60);
const ELSEWHERE: [Cell; 1] = [(1000, 1000, 1000)];

/// A row of `n` stone cells (free in a Village: Stone is plentiful).
fn row(name: &str, n: u8) -> PlanData {
    design(name, n)
}

/// A stone floor under `plan` at `at` and air over it, so a start validates.
pub(super) fn prepare(h: &mut TestHost, plan: &PlanData, at: Cell) {
    for x in 0..i32::from(plan.width) {
        for z in 0..i32::from(plan.depth) {
            h.server.world.set_block(at.0 + x, at.1, at.2 + z, block::STONE);
            for y in 1..=i32::from(plan.height) {
                h.server.world.set_block(at.0 + x, at.1 + y, at.2 + z, block::AIR);
            }
        }
    }
}

/// A seat's Auto start as `choose_auto_build` makes it: the keep's admission, the placement check and the
/// quote the panel showed (`start_admitted_build`), then, on `Ok`, the starter key and the crew grant. The
/// mode is the world's. `Ok(granted)`.
pub(super) fn auto(h: &mut TestHost, seat: usize, plan: &PlanData, at: Cell, inv: &mut Inventory) -> Result<bool, BuildStartError> {
    prepare(h, plan, at);
    let quoted = plan::quote_rows(&crate::places::paid_cells(&h.server.world, plan, at, 0));
    let mode = if h.server.world.places.creative { "creative" } else { "survival" };
    let reg = BlockRegistry::new();
    let (world, ecs) = (&mut h.server.world, &h.server.ecs);
    plan::start_admitted_build(world, ecs, &reg, mode, plan.clone(), 0, at, inv, &ELSEWHERE, &quoted)?;
    let starter = AuthorKey::seat(seat);
    h.server.world.authors.set_starter(at, starter.as_ref());
    Ok(crews::grant_after_start(&mut h.server.world, at, starter.as_ref()))
}

/// [`auto`] with an empty bag (every cell is free in the Village).
fn auto_free(h: &mut TestHost, seat: usize, plan: &PlanData, at: Cell) -> bool {
    auto(h, seat, plan, at, &mut Inventory::new()).expect("the start succeeds")
}

/// [`auto`] with eight stone in the bag, for a start where Stone may not be free (below Village, quiet).
fn auto_stocked(h: &mut TestHost, seat: usize, plan: &PlanData, at: Cell) -> bool {
    let mut inv = Inventory::new();
    assert!(inv.add_item(ItemStack::new_block(block::STONE, 8)).is_none());
    auto(h, seat, plan, at, &mut inv).expect("the start succeeds")
}

fn cursor(h: &TestHost, at: Cell) -> Option<usize> {
    h.server.world.construction_anchors.get(&at).map(|d| d.placed_index)
}

/// The world's Creative switch as an owning server's tick writes it (`sync_places_creative`).
fn creative(h: &mut TestHost, on: bool) {
    h.server.is_creative = on;
    h.server.world.places.creative = on;
}

/// Server ticks, one at a time, until the build at `at` moves: how far its cursor moved on that beat
/// (a build that completed on it counts its remaining cells).
fn next_beat(h: &mut TestHost, at: Cell) -> usize {
    h.server.simulates_block_machines = true;
    let before = cursor(h, at).expect("a build under way");
    let len = h.server.world.construction_anchors[&at].plan.cells.len();
    for _ in 0..4 {
        h.tick(1);
        match cursor(h, at) {
            Some(now) if now != before => return now - before,
            Some(_) => {}
            None => return len - before,
        }
    }
    panic!("no beat in four ticks");
}

/// Run beats until the build at `at` is gone.
fn finish(h: &mut TestHost, at: Cell) {
    h.server.simulates_block_machines = true;
    for _ in 0..400 {
        if cursor(h, at).is_none() {
            return;
        }
        h.tick(1);
    }
    panic!("the build never completed");
}

/// Set the Place's first `n` rungs plentiful (and the rest short), alive.
fn stage_rungs(h: &mut TestHost, n: usize) {
    let p = h.server.world.places.places.get_mut(&key()).expect("the Place");
    for (i, r) in p.rungs.iter_mut().enumerate() {
        let on = i < n;
        *r = RungState { progress: if on { crate::places::state::FULL } else { 0 }, plentiful: on };
    }
}

fn stage(h: &TestHost) -> Stage {
    h.server.world.places.places[&key()].stage()
}

fn add_member(h: &mut TestHost, who: AuthorKey) {
    let p = h.server.world.places.places.get_mut(&key()).expect("the Place");
    p.members.insert(who, Member { joined_seq: 9, joined_lived_day: 1, last_name: "Sam".into() });
}

// ── T1: the grant and the pace ───────────────────────────────────────

/// T1a — the founder's Auto start in a Village has a crew: its row, and its first beat stamps four cells.
/// A member who joined later gets one too.
#[test]
fn a_members_build_in_a_village_is_raised_four_cells_a_beat() {
    let mut h = free_world();
    assert_eq!(stage(&h), Stage::Village);
    let plan = row("Founder's row", 12);
    assert!(auto_free(&mut h, 0, &plan, AT), "the founder's start is granted");
    assert!(h.server.world.places.crews.contains(&AT));
    assert_eq!(next_beat(&mut h, AT), CREW_CELLS_PER_BEAT, "the first eligible beat");
    assert_eq!(cursor(&h, AT), Some(4));
    assert_eq!(next_beat(&mut h, AT), CREW_CELLS_PER_BEAT);

    let mut h = free_world();
    let later = AuthorKey::Local(2);
    add_member(&mut h, later.clone());
    assert!(auto_free(&mut h, 2, &plan, AT), "a later member's start is granted");
    assert_eq!(next_beat(&mut h, AT), CREW_CELLS_PER_BEAT);
}

/// T1b — the stage and Life: a Hamlet grants none, a Village and a Town do; a quiet or unmeasured Place
/// grants none. The anchor's own column decides: an anchor inside the Place with its row running over the
/// edge is granted; an anchor just outside, with the founder standing inside, is not.
#[test]
fn only_an_alive_village_or_town_grants_and_the_anchors_column_decides() {
    let plan = row("Stage row", 8);
    for (n, want, label) in [(3, false, "Hamlet"), (4, true, "Village"), (5, true, "Town")] {
        let mut h = free_world();
        stage_rungs(&mut h, n);
        assert_eq!(format!("{:?}", stage(&h)), label);
        assert_eq!(auto_stocked(&mut h, 0, &plan, AT), want, "{label}");
        assert_eq!(next_beat(&mut h, AT), if want { 4 } else { 2 }, "{label}");
    }
    for (life, known, label) in [(0, true, "quiet"), (1000, false, "unmeasured")] {
        let mut h = free_world();
        {
            let p = h.server.world.places.places.get_mut(&key()).unwrap();
            (p.life, p.life_known) = (life, known);
        }
        assert!(!auto_stocked(&mut h, 0, &plan, AT), "{label}: no crew");
        assert_eq!(next_beat(&mut h, AT), 2, "{label}");
    }
    // The footprint's east edge is the chunk line at x = 112.
    let mut h = free_world();
    h.teleport_player(0, Vec3::new(130.5, Y as f32, 60.5));
    let inside = (108, Y - 1, 60);
    assert!(auto_stocked(&mut h, 0, &plan, inside), "the anchor's column is the Place's, the player outside");
    let mut h = free_world();
    h.teleport_player(0, Vec3::new(100.5, Y as f32, 60.5));
    assert!(!auto_stocked(&mut h, 0, &plan, (112, Y - 1, 60)), "the anchor just outside, the player inside");
}

/// T1c — a Creative world and a world at pace 0, each otherwise eligible: no grant.
#[test]
fn creative_and_pace_zero_grant_no_crew() {
    let plan = row("Creative row", 8);
    let mut h = free_world();
    creative(&mut h, true);
    assert!(!auto_free(&mut h, 0, &plan, AT), "Creative: no crew");
    assert!(h.server.world.places.crews.is_empty());
    let mut h = free_world();
    h.server.world.pace = 0;
    let mut inv = Inventory::new();
    assert!(inv.add_item(ItemStack::new_block(block::STONE, 8)).is_none());
    assert_eq!(auto(&mut h, 0, &plan, AT, &mut inv), Ok(false), "pace 0: no crew");
    assert!(h.server.world.places.crews.is_empty());
}

/// T1d — a granted build switched to Creative stamps two a beat and keeps its row; back in Survival, four.
#[test]
fn creative_pauses_a_crew_and_survival_resumes_it() {
    let mut h = free_world();
    let plan = row("Paused row", 20);
    assert!(auto_free(&mut h, 0, &plan, AT));
    assert_eq!(next_beat(&mut h, AT), 4);
    creative(&mut h, true);
    assert_eq!(next_beat(&mut h, AT), 2, "Creative: the ordinary pace");
    assert!(h.server.world.places.crews.contains(&AT), "the row is kept");
    creative(&mut h, false);
    assert_eq!(next_beat(&mut h, AT), 4, "Survival again: the crew");
    h.server.world.pace = 0;
    assert_eq!(next_beat(&mut h, AT), 2, "pace 0: the ordinary pace");
    assert!(h.server.world.places.crews.contains(&AT));
}

// ── T2: guests ───────────────────────────────────────────────────────

/// T2 — a guest's start in the same Village gets no crew, even when it shows the member's name.
#[test]
fn a_guest_gets_no_crew_even_with_a_members_name() {
    let mut h = free_world();
    h.server.world.places.places.get_mut(&key()).unwrap().members.get_mut(&MEMBER).unwrap().last_name = "Sam".into();
    h.server.world.places.roster.set([(MEMBER, "Sam".to_string()), (AuthorKey::Local(1), "Sam".to_string())]);
    let plan = row("Guest row", 8);
    assert_eq!(crews::panel_line(&h.server.world, AT, Some(&AuthorKey::Local(1))), Some(crews::GUEST_LINE));
    assert_eq!(crews::panel_line(&h.server.world, AT, Some(&MEMBER)), Some(crews::MEMBER_LINE));
    assert!(!auto_free(&mut h, 1, &plan, AT), "the guest (seat 1, named Sam too) is refused a crew");
    assert_eq!(next_beat(&mut h, AT), 2);
    let other = (AT.0, AT.1, AT.2 + 4);
    assert!(auto_free(&mut h, 0, &plan, other), "the member is granted");
    assert_eq!(h.server.world.places.crews.iter().copied().collect::<Vec<_>>(), vec![other]);
    assert_eq!(crews::panel_line(&h.server.world, AT, None), Some(crews::GUEST_LINE), "no key is no member");
}

// ── T3: the start rechecks ───────────────────────────────────────────

/// T3 — the panel line is advisory: it said "crew", then the stage drops before Auto; the start succeeds at
/// the ordinary pace with no row. A refused start writes no row and leaves another anchor's row alone.
#[test]
fn the_start_decides_the_crew_and_a_refused_start_touches_no_row() {
    let mut h = free_world();
    let plan = row("Drop row", 8);
    prepare(&mut h, &plan, AT);
    let quote_before = plan::quote_rows(&crate::places::paid_cells(&h.server.world, &plan, AT, 0));
    assert_eq!(crews::panel_line(&h.server.world, AT, Some(&MEMBER)), Some(crews::MEMBER_LINE), "the panel opens eligible");
    stage_rungs(&mut h, 3);
    assert_eq!(crews::panel_line(&h.server.world, AT, Some(&MEMBER)), None, "drawn again: no line");
    assert_eq!(plan::quote_rows(&crate::places::paid_cells(&h.server.world, &plan, AT, 0)), quote_before, "the quote is unchanged");
    assert!(!auto_free(&mut h, 0, &plan, AT), "no crew at the start");
    assert!(h.server.world.places.crews.is_empty());
    assert_eq!(next_beat(&mut h, AT), 2);

    // A row at another anchor, then a start refused (its placement): nothing written, that row kept.
    let mut h = free_world();
    let other = (AT.0, AT.1, AT.2 + 6);
    assert!(auto_free(&mut h, 0, &plan, other));
    let blocked = (AT.0, AT.1, AT.2 - 6);
    let mut inv = Inventory::new();
    prepare(&mut h, &plan, blocked);
    h.server.world.set_block(blocked.0 + 1, blocked.1 + 1, blocked.2, block::STONE);
    let reg = BlockRegistry::new();
    let quoted = plan::quote_rows(&crate::places::paid_cells(&h.server.world, &plan, blocked, 0));
    let r = plan::start_admitted_build(&mut h.server.world, &h.server.ecs, &reg, "survival", plan.clone(), 0, blocked, &mut inv, &ELSEWHERE, &quoted);
    assert!(matches!(r, Err(BuildStartError::Placement(_))), "{r:?}");
    assert_eq!(h.server.world.places.crews.iter().copied().collect::<Vec<_>>(), vec![other], "the other row is untouched");
}

// ── T4: the scrubs ───────────────────────────────────────────────────

/// T4 — every new build starts with no crew (a stale row at an empty anchor goes at the start); a cancel,
/// a completion through the machine phase and `World::clear` each remove the row.
#[test]
fn every_start_and_every_removal_clears_the_anchors_row() {
    // A stale row where no build stands: a guest's start there must not inherit it.
    let mut h = free_world();
    h.server.world.places.crews.insert(AT);
    let plan = row("Stale row", 12);
    assert!(!auto_free(&mut h, 1, &plan, AT), "the guest's start");
    assert!(!h.server.world.places.crews.contains(&AT), "the start scrubbed the stale row");
    assert_eq!(next_beat(&mut h, AT), BLOCKS_PER_BUILD_TICK);

    // Cancel (the lifecycle API; no ordinary production caller today).
    let mut h = free_world();
    assert!(auto_free(&mut h, 0, &plan, AT));
    let rest = plan::cancel_build(&mut h.server.world, AT, &mut Inventory::new());
    assert!(rest.is_empty());
    assert!(h.server.world.places.crews.is_empty(), "cancel removes it at once");

    // Completion through the machine phase.
    let mut h = free_world();
    assert!(auto_free(&mut h, 0, &plan, AT));
    finish(&mut h, AT);
    assert!(h.server.world.places.crews.is_empty(), "completion removes it at once");

    // World::clear.
    let mut w = World::new();
    w.places.crews.insert(AT);
    w.clear();
    assert!(w.places.crews.is_empty());
}

// ── T5: commissions ──────────────────────────────────────────────────

/// T5 — a commission never has a crew: its real insertion scrubs a stale row at its site; a row injected
/// after the insertion gives no boost (the Builder's own beat stamps two, never four); a restore drops it.
#[test]
fn a_commission_never_has_a_crew() {
    use super::plan_keep_budget::{drive, site, status, try_confirm, wall};
    use crate::builder::{self, CommissionStatus};
    let mut h = super::plan_keep::host();
    let plan = wall("Commission wall");
    let at = site(1);
    h.server.world.places.crews.insert(at);
    let villager = try_confirm(&mut h, &plan, at).expect("the commission");
    drive(&mut h, villager, |s| matches!(s, Some(CommissionStatus::Building { .. })));
    assert!(h.server.world.construction_anchors[&at].builder_credit.is_some(), "the real insertion");
    assert!(!h.server.world.places.crews.contains(&at), "the insertion scrubbed the stale row");

    // A row injected after the insertion: the Builder's beat stays two.
    h.server.world.places.crews.insert(at);
    let mut deltas = Vec::new();
    for t in 100_000..100_012u64 {
        let before = h.server.world.construction_anchors[&at].placed_index;
        builder::process_builder_commissions(&mut h.server.ecs, &mut h.server.world, t, |_| true);
        deltas.push(h.server.world.construction_anchors[&at].placed_index - before);
    }
    assert!(deltas.iter().all(|&d| d == 0 || d == BLOCKS_PER_BUILD_TICK), "{deltas:?}");
    assert!(deltas.contains(&BLOCKS_PER_BUILD_TICK), "it builds: {deltas:?}");
    assert!(matches!(status(&h, villager), Some(CommissionStatus::Building { .. })));

    // The restore drops the commission's row.
    let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
    let saved = save::build_world_save(&h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(saved.places.as_ref().map(|p| p.crews.clone()), Some(vec![at]), "the save carries the row");
    let mut back = World::new();
    save::apply_world_save_state(&mut back, &saved);
    assert!(back.construction_anchors.contains_key(&at));
    assert!(back.places.crews.is_empty(), "the restore drops a commission's row");
}

// ── T6: every writer ─────────────────────────────────────────────────

/// A seat's Survival build of `plan` at `at` under way, nothing locked.
fn survival_anchor(plan: PlanData, at: Cell) -> crate::plan::ConstructionAnchorData {
    crate::plan::ConstructionAnchorData { is_creative_build: false, ..super::plan_keep::anchor_data(plan, at) }
}

/// A world holding a crew's build under way (at `AT`, two cells stamped), an orphan row (no anchor) and a
/// commission's row (its anchor has a Builder credit).
fn three_rows(w: &mut World) -> (Cell, Cell) {
    let plan = row("Saved row", 12);
    w.pace = 2;
    for x in 0..12 {
        w.set_block(AT.0 + x, AT.1, AT.2, block::STONE);
    }
    w.construction_anchors.insert(AT, survival_anchor(plan.clone(), AT));
    let orphan = (7, 70, 7);
    let commission = (AT.0, AT.1, AT.2 + 10);
    let mut c = survival_anchor(plan, commission);
    c.builder_credit = Some(crate::builder::BuilderCredit { villager_name: "B".into(), village_name: None, commissioner_npub: String::new() });
    c.is_creative_build = true;
    w.construction_anchors.insert(commission, c);
    w.places.crews.extend([AT, orphan, commission]);
    (orphan, commission)
}

/// The build at `AT` in `w`, one beat of the stamp: how many cells it advanced, and whether at crew pace.
fn one_beat(w: &mut World) -> (usize, bool) {
    let step = plan::tick_build_reporting(w, AT);
    (step.placed.len() + step.skipped.len(), step.crew)
}

/// T6 — a valid in-progress crew survives native, autosave, the server writer and the web archive; the
/// orphan and the commission rows are dropped; the valid row's next beat is four.
#[test]
fn a_crew_row_survives_every_writer_and_the_bad_rows_are_dropped() {
    use super::places_interrupted::{Rig, SITES};
    let _root = WorldsRootGuard::new("s7-writers");
    for site in SITES {
        let mut rig = Rig::new(site, "s7-crew");
        three_rows(rig.world());
        rig.save().unwrap_or_else(|e| panic!("{site:?}: {e}"));
        crews::WARNINGS.with(|w| w.borrow_mut().clear());
        let mut back = rig.load();
        assert_eq!(back.places.crews.iter().copied().collect::<Vec<_>>(), vec![AT], "{site:?}: only the valid row");
        let warned = crews::WARNINGS.with(|w| w.borrow().clone());
        assert_eq!(warned.len(), 1, "{site:?}: one warning line: {warned:?}");
        assert!(warned[0].starts_with("places: dropped 2 crew rows"), "{site:?}: {warned:?}");
        assert_eq!(one_beat(&mut back), (4, true), "{site:?}: the next beat is the crew's");
    }
    // The web build's own writer: its record builder (`save::try_build_world_save`, the one builder every writer
    // uses and what the wasm32 `save_world` packs), packed as it packs it, unpacked to play, its meta's rules
    // applied as a world entry applies them (the pace is the meta's, never forced here).
    let mut w = World::new();
    three_rows(&mut w);
    let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
    let saved = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(saved.places.as_ref().map(|p| p.crews.len()), Some(3), "the web record carries field 64 as it stands");
    let mut meta = WorldMeta::new("w");
    meta.pace = 2;
    let bytes = crate::world_archive::pack_world(&meta, &saved, &w, &[]).unwrap();
    let mut back = World::new();
    let (meta_back, unpacked, _) = crate::world_archive::unpack_world_to_play(&bytes, &mut back).unwrap();
    save::apply_world_save_state(&mut back, &unpacked);
    back.apply_meta_rules(&meta_back);
    assert_eq!(back.pace, 2, "web: the meta's pace");
    assert_eq!(back.places.crews.iter().copied().collect::<Vec<_>>(), vec![AT], "web: only the valid row");
    assert_eq!(one_beat(&mut back), (4, true), "web: the next beat is the crew's");
}

// ── T7a: a checkpoint and a handover ─────────────────────────────────

/// T7a — a bound authority checkpoint (a Keep's restore) resumes the crew's build at four a beat; a
/// handover's pack and import, opened by the successor, does too (`handover::checkpoint::tests`). Neither
/// forces the pace or calls the stamp directly: the world's meta holds pace 2, the restored server takes it
/// from there as any open does, and its first beat is its own machine tick.
#[test]
fn a_checkpoint_and_a_handover_resume_a_crew_at_its_pace() {
    crate::handover::checkpoint::tests::a_handed_over_crew_resumes_at_its_pace();

    let _root = WorldsRootGuard::new("s7-keep-crew");
    let mut a = super::authority_checkpoint::fixture("s7-keep-crew", 1);
    super::twin_run::run_to(&mut a, 20);
    let (cx, cz) = *a.server.loaded_columns.iter().min().expect("a column is held");
    let at = (cx * 16 + 1, 120, cz * 16 + 1);
    let plan = row("Kept row", 8);
    {
        let mut meta = save::load_world_meta(&a.server.world_name);
        meta.pace = 2;
        save::save_world_meta(&a.server.world_name, &meta).expect("the meta holds pace 2");
        let w = &mut a.server.world;
        w.pace = 2;
        w.set_block(at.0, at.1, at.2, block::DIRT);
        w.construction_anchors.insert(at, survival_anchor(plan.clone(), at));
        w.places.crews.insert(at);
    }
    let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut a);
    let b = super::authority_checkpoint::restore(&a, &bytes).expect("the checkpoint restores");
    assert!(b.world.places.crews.contains(&at), "the row came back");
    assert_eq!(b.world.pace, 2, "the restored world runs at its meta's pace");
    let mut b = TestHost::adopt(b);
    assert_eq!(next_beat(&mut b, at), CREW_CELLS_PER_BEAT, "the resumed build's first beat is the crew's");
    assert_eq!(cursor(&b, at), Some(4));
}

// ── T7b: the restore's bounds ────────────────────────────────────────

/// A handover's neutral save of `w`'s anchors and field 64 (so the handover's bounded decode, which refuses
/// anything personal, decodes it whole when nothing is crafted).
fn neutral_of(w: &World) -> save::WorldSave {
    let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
    let record = save::build_world_save(w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut s = crate::handover::checkpoint::tests::neutral_save_for_tests(42);
    s.construction_anchors = record.construction_anchors;
    s.places = record.places;
    s
}

/// An encoded save holding one crew row at a marker cell (and one valid crew build at `AT`).
fn save_with_marker_crew() -> (Vec<u8>, usize) {
    const MARK: Cell = (0x5A5A_5A5A, 0x2B2B_2B2B, 0x3C3C_3C3C);
    let mut w = World::new();
    three_rows(&mut w);
    w.places.crews.clear();
    w.places.crews.insert(MARK);
    let bytes = crate::save_format::encode_world_save(&neutral_of(&w)).unwrap();
    let pat: Vec<u8> = [MARK.0, MARK.1, MARK.2].iter().flat_map(|v| v.to_le_bytes()).collect();
    let at = bytes.windows(pat.len()).position(|w| w == pat.as_slice()).expect("the marker row is in the bytes");
    (bytes, at)
}

/// T7b — what a world file can hand the crew filter is bounded at every intake. A crew list claiming a
/// huge length, or cut off part-way, is refused (or, with no footer, the tolerant reader drops the
/// damaged field) at the native and autosave reads, the archive and the handover's bounded decode; at the
/// record decode the refusal is the remaining-bytes decode limit's own (`SizeLimit`), not a plain end of
/// input. The handover's 64 MiB `world.dat` cap is pinned at its boundary here. The archive's decompressed
/// cap (`MAX_IMPORT_DECOMPRESSED_BYTES`, 512 MiB, too large to build here) is pinned by `save`'s
/// `read_bounded_*` tests. A legitimately encoded list of thousands of orphans restores to no more rows
/// than there are anchors, with one warning line naming at most four cells.
#[test]
fn oversized_and_truncated_crew_input_is_bounded_at_every_intake() {
    let (bytes, at) = save_with_marker_crew();
    assert!(save::read_world_save(&bytes).is_ok() && !crate::handover::checkpoint::tests::bounded_world_decode_refuses(&bytes), "controls: the uncrafted bytes decode at every reader");
    let footer = crate::save_format::footer_bytes(crate::save_format::SAVE_FORMAT_VERSION);
    let has_footer = bytes.ends_with(&footer);
    let payload_end = if has_footer { bytes.len() - footer.len() } else { bytes.len() };
    // The decode limit's own refusal, told apart from a plain end of input (which would also reject these
    // short bodies were the limit gone): `places` fails with bincode's `SizeLimit`.
    let size_limited = |label: &str| {
        let failed = save::TAIL_FAILURES.with(|f| std::mem::take(&mut *f.borrow_mut()));
        assert!(
            failed.iter().any(|(name, kind)| *name == "places" && kind == "SizeLimit"),
            "{label}: field 64's place record is refused by the decode limit, not by running out: {failed:?}"
        );
    };
    for len in [1u64 << 40, 1u64 << 63, u64::MAX] {
        let mut huge = bytes.clone();
        huge[at - 8..at].copy_from_slice(&len.to_le_bytes());
        save::TAIL_FAILURES.with(|f| f.borrow_mut().clear());
        assert!(save::read_world_save(&huge).is_err(), "{len}: a current file is refused whole");
        size_limited(&format!("{len} with a footer"));
        let (tolerant, damaged) = save::read_world_save_reporting(&huge[..payload_end]).expect("the tolerant read");
        assert!(damaged && tolerant.places.is_none(), "{len}: no footer: the damaged field is dropped");
        size_limited(&format!("{len} with no footer"));
        assert!(crate::handover::checkpoint::tests::bounded_world_decode_refuses(&huge), "{len}: the handover's bounded decode");
        for (i, intake) in ["folder", "autosave", "archive"].into_iter().enumerate() {
            assert!(load_crafted(&format!("s7-huge-{i}-{len}"), intake, &huge).is_err(), "{intake} {len}: refused");
        }
    }
    // Cut off after the marker row's first coordinate.
    let mut cut = bytes[..at + 4].to_vec();
    save::TAIL_FAILURES.with(|f| f.borrow_mut().clear());
    let (tolerant, damaged) = save::read_world_save_reporting(&cut).expect("the tolerant read");
    assert!(damaged && tolerant.places.is_none(), "a field cut part-way is dropped");
    size_limited("cut");
    cut.extend_from_slice(&footer);
    assert!(save::read_world_save(&cut).is_err(), "with a footer: refused");
    assert!(crate::handover::checkpoint::tests::bounded_world_decode_refuses(&cut));
    for (i, intake) in ["folder", "autosave", "archive"].into_iter().enumerate() {
        assert!(load_crafted(&format!("s7-cut-{i}"), intake, &cut).is_err(), "{intake}: a cut field is refused");
    }

    // Thousands of orphans (and duplicates of the valid row), through each intake: no more rows than
    // anchors, one line, four examples.
    let mut w = World::new();
    three_rows(&mut w);
    for i in 0..5000 {
        w.places.crews.insert((i, 200, -i));
    }
    let mut s = neutral_of(&w);
    s.places.as_mut().unwrap().crews.extend([AT, AT, AT]);
    let bytes = crate::save_format::encode_world_save(&s).unwrap();
    for (i, intake) in ["folder", "autosave", "archive", "handover"].into_iter().enumerate() {
        crews::WARNINGS.with(|w| w.borrow_mut().clear());
        let back = load_crafted(&format!("s7-many-{i}"), intake, &bytes).unwrap_or_else(|e| panic!("{intake}: {e}"));
        assert!(back.places.crews.len() <= back.construction_anchors.len(), "{intake}: no more rows than anchors");
        assert_eq!(back.places.crews.iter().copied().collect::<Vec<_>>(), vec![AT], "{intake}");
        let warned = crews::WARNINGS.with(|w| w.borrow().clone());
        assert_eq!(warned.len(), 1, "{intake}: one line");
        assert!(warned[0].starts_with("places: dropped 5005 crew rows"), "{intake}: {warned:?}");
        assert!(warned[0].matches('(').count() <= 1 + crews::MAX_WARNED_EXAMPLES, "{intake}: at most four examples: {warned:?}");
    }
    // The handover's whole-file byte cap, at its boundary: one byte over is refused by the cap itself; at
    // the cap the file gets past it (and is refused later, for its content).
    let cap = crate::handover::checkpoint::WORLD_DATA_BYTES;
    let over = crate::handover::checkpoint::tests::bounded_world_decode(&vec![0u8; cap + 1]).err().expect("over the cap");
    assert_eq!(format!("{over:?}"), r#"Limit("world.dat bytes")"#, "one byte over: the byte cap");
    let at_cap = crate::handover::checkpoint::tests::bounded_world_decode(&vec![0u8; cap]).err().expect("not a save");
    assert_ne!(format!("{at_cap:?}"), r#"Limit("world.dat bytes")"#, "at the cap: past the byte cap");
    let mut many: Vec<Cell> = (0..10_000).map(|i| (i, 1, i)).collect();
    let dropped = crews::filter_restored(&mut many, &Default::default());
    assert!(many.is_empty());
    assert_eq!((dropped.count, dropped.examples.len()), (10_000, crews::MAX_WARNED_EXAMPLES));
}

/// Open the world.dat `bytes` through one intake, with `AT`'s floor as its only chunk: the native folder
/// load, the autosave load, the web archive (unpacked to play, then applied), or the handover's bounded
/// decode (then applied).
fn load_crafted(name: &str, intake: &str, bytes: &[u8]) -> Result<World, String> {
    let _root = WorldsRootGuard::new(name);
    let mut w = World::new();
    match intake {
        "folder" | "autosave" => {
            let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
            let mut src = World::new();
            src.set_block(AT.0, AT.1, AT.2, block::STONE);
            if intake == "folder" {
                save::save_world(name, &src, std::slice::from_ref(&slot), 42, &[], &[], None, None)?;
                std::fs::write(save::world_dir(name).join("world.dat"), bytes).unwrap();
                save::load_world(name, &mut w).map(|_| ())?;
            } else {
                save::autosave_world(name, &src, std::slice::from_ref(&slot), 42, &[], &[], None, None)?;
                std::fs::write(save::world_dir(name).join("autosave").join("world.dat"), bytes).unwrap();
                save::load_autosave(name, &mut w).map(|_| ())?;
            }
        }
        "archive" => {
            let archive = crate::world_archive::tests::archive_with_world_dat(&WorldMeta::new("crafted"), bytes);
            let (_, s, _) = crate::world_archive::unpack_world_to_play(&archive, &mut w)?;
            save::apply_world_save_state(&mut w, &s);
        }
        "handover" => {
            let s = crate::handover::checkpoint::tests::bounded_world_decode(bytes).map_err(|e| format!("{e:?}"))?;
            save::apply_world_save_state(&mut w, &s);
        }
        _ => unreachable!(),
    }
    Ok(w)
}

// ── T9: no count reaches the pace; slip ──────────────────────────────

/// T9a — the pace does not follow the number of seats or of villagers: four with one seat and none, with
/// three more seats standing by, and with eight villagers round the site.
#[test]
fn the_crews_pace_reads_no_player_or_villager_count() {
    let plan = row("Count row", 40);
    let mut h = free_world();
    assert!(auto_free(&mut h, 0, &plan, AT));
    h.server.ecs.clear();
    assert_eq!(next_beat(&mut h, AT), 4, "one seat, no villagers");
    for i in 0..8 {
        crate::entity::spawn_mob(&mut h.server.ecs, crate::mob::MobType::Villager, Vec3::new(AT.0 as f32 + i as f32, Y as f32, AT.2 as f32 + 2.5));
    }
    assert_eq!(next_beat(&mut h, AT), 4, "eight villagers");

    let mut h = TestHost::start_with(crate::test_harness::TestConfig { num_players: 4, ..Default::default() });
    h.server.world.pace = 2;
    super::places::lived_days(&mut h.server.world, 4);
    super::places::place_hearth(&mut h.server.world, (44, Y, 44), &MEMBER).expect("a Place");
    rungs(&mut h, true);
    for i in 0..4 {
        h.teleport_player(i, Vec3::new(AT.0 as f32 + i as f32, Y as f32 + 4.0, AT.2 as f32 - 3.0));
    }
    assert!(auto_free(&mut h, 0, &plan, AT));
    assert_eq!(next_beat(&mut h, AT), 4, "four seats");
}

/// T9b — slip: a build first shown to have its crew keeps four a beat after its Place drops below Village.
#[test]
fn a_running_crew_keeps_its_pace_when_the_place_slips() {
    let mut h = free_world();
    let plan = row("Slip row", 20);
    assert!(auto_free(&mut h, 0, &plan, AT));
    assert!(h.server.world.places.crews.contains(&AT));
    assert_eq!(next_beat(&mut h, AT), 4, "the crew is proved first");
    stage_rungs(&mut h, 2);
    assert_eq!(stage(&h), Stage::Camp);
    assert_eq!(next_beat(&mut h, AT), 4, "slip: the crew stays");
}

// ── T8: the dedicated path, beat by beat ─────────────────────────────

/// A row of `n` Glass cells: Glass has no material class, so it is never free in a Place and every cell is
/// paid from the lock.
fn glass_row(name: &str, n: u8) -> PlanData {
    let mut p = row(name, n);
    for c in &mut p.cells {
        c.block_id = block::GLASS;
    }
    p.derivation_chain[0].plan_hash = plan::content_hash(&p);
    p
}

/// Glass units still locked at `at` (0 once the build is gone).
fn glass_locked(h: &TestHost, at: Cell) -> u32 {
    h.server.world.construction_anchors.get(&at).map_or(0, |d| {
        d.locked_materials.iter().filter(|s| s.item == crate::item::Item::Block(block::GLASS)).map(|s| u32::from(s.count)).sum()
    })
}

/// Glass lying on the ground (what a completion spills).
fn glass_on_ground(h: &TestHost) -> u32 {
    h.server
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, it)| it.stack.item == crate::item::Item::Block(block::GLASS))
        .map(|(_, it)| u32::from(it.stack.count))
        .sum()
}

/// Every beat lands exactly `gap` ticks after the one before, with nothing on the ticks between (not only
/// round the first beat), and nothing after the last.
fn assert_cadence(steps: &[usize], gap: usize, label: &str) {
    let beats: Vec<usize> = steps.iter().enumerate().filter(|(_, s)| **s > 0).map(|(i, _)| i).collect();
    assert!(beats.len() >= 2, "{label}: {steps:?}");
    for w in beats.windows(2) {
        assert_eq!(w[1] - w[0], gap, "{label}: a beat every {gap} ticks: {steps:?}");
    }
}

/// T8 (dedicated) — a world moved to a dedicated server with a crew's build of paid cells (Glass, every one
/// locked from the bag) under way: through the owned machine tick, exactly four cells on each due beat, every
/// beat four ticks after the last and none between, the lock spent four units a beat (one per paid stamp),
/// and the same stamps, plaque and empty lock as the build at the ordinary pace in twice the beats, with
/// nothing spilled.
#[test]
fn a_dedicated_server_runs_a_moved_crew_four_cells_a_beat() {
    let _root = WorldsRootGuard::new("s7-dedicated");
    let name = "s7-dedicated-world".to_string();
    let plan = glass_row("Moved row", 10);
    let run = |crew: bool| -> (Vec<usize>, Vec<u32>, Vec<(block::BlockId, bool)>) {
        let mut h = free_world();
        let mut bag = Inventory::new();
        assert!(bag.add_item(ItemStack::new_block(block::GLASS, 10)).is_none());
        assert!(auto(&mut h, 0, &plan, AT, &mut bag).expect("the start"));
        assert_eq!((glass_locked(&h, AT), plan::inventory_block_count(&bag, block::GLASS)), (10, 0), "every cell paid at the start");
        if !crew {
            crews::scrub(&mut h.server.world, AT);
        }
        h.server.world_name = name.clone();
        h.server.try_save().expect("saved");
        let mut server = crate::server::GameServer::new(0, name.clone(), 42);
        server.initial_load_generating(false).expect("the moved world opens");
        server.simulates_block_machines = true;
        let mut d = TestHost::adopt(server);
        d.server.world.pace = 2;
        assert_eq!(d.server.world.places.crews.contains(&AT), crew);
        assert_eq!(glass_locked(&d, AT), 10, "the lock moved with the world");
        let mut steps = Vec::new();
        let mut locks = Vec::new();
        let mut last = cursor(&d, AT).unwrap();
        for _ in 0..40 {
            d.tick(1);
            let now = cursor(&d, AT).unwrap_or(plan.cells.len());
            if now != last {
                locks.push(glass_locked(&d, AT));
            }
            steps.push(now - last);
            last = now;
        }
        assert!(cursor(&d, AT).is_none(), "completed");
        assert!(d.server.world.places.crews.is_empty(), "completion took the row");
        assert_eq!(glass_on_ground(&d), 0, "nothing left over to spill");
        let cells = (0..12).map(|x| (d.get_block(AT.0 + x, Y, AT.2), d.server.world.is_free_cell(AT.0 + x, Y, AT.2))).collect();
        (steps, locks, cells)
    };
    crate::block_machines::DEDICATED_CREW_RECORDS.with(|c| c.set(0));
    let (crew_steps, crew_locks, crew_cells) = run(true);
    // T10 (the dedicated route): the production owned machine phase stamped a crew's cells and its own batch
    // carried no crew record (no local client to show them to).
    assert_eq!(crate::block_machines::DEDICATED_CREW_RECORDS.with(|c| c.get()), 0, "the dedicated batch holds no crew record");
    let (plain_steps, plain_locks, plain_cells) = run(false);
    assert_eq!(crew_steps.iter().copied().filter(|&s| s > 0).collect::<Vec<_>>(), vec![4, 4, 2], "four a beat, the last beat what is left");
    assert_cadence(&crew_steps, 4, "crew");
    let first = crew_steps.iter().position(|&s| s > 0).unwrap();
    assert_eq!(crew_steps[..first].iter().sum::<usize>(), 0);
    assert_eq!(crew_locks, vec![6, 2, 0], "one locked unit per paid stamp, four a beat");
    assert_eq!(plain_steps.iter().copied().filter(|&s| s > 0).collect::<Vec<_>>(), vec![2, 2, 2, 2, 2]);
    assert_cadence(&plain_steps, 4, "plain");
    assert_eq!(plain_locks, vec![8, 6, 4, 2, 0]);
    assert!(crew_cells[..10].iter().filter(|c| **c != (block::ARCHITECT_PLAQUE, false)).all(|c| *c == (block::GLASS, false)), "paid Glass, never free: {crew_cells:?}");
    assert_eq!(crew_cells, plain_cells, "the same stamps, bits and plaque");
}

// ── T11: the accepted downgrade limit ────────────────────────────────

/// T11 — PINS AN ACCEPTED LIMIT (T §15, the S7 plan's ruling 1). A pre-S7 build neither scrubs nor removes a
/// crew row: a world opened in one keeps the row after the crew's build completes there, and a guest's
/// later build at the same anchor keeps it too. Back in this build, that row is valid (its anchor is a
/// Survival, non-commission build), so the guest's build runs at four. Nothing appears and nothing is
/// disclosed. A later fix (binding the grant to the build, a layout change) must change this test on purpose.
#[test]
fn a_row_left_by_a_pre_s7_build_raises_a_guests_build_at_that_anchor() {
    let _root = WorldsRootGuard::new("s7-downgrade");
    let mut h = free_world();
    let plan = row("Downgrade row", 12);
    assert!(auto_free(&mut h, 0, &plan, AT));
    // What a pre-S7 build would do: complete the build without touching `crews`, then start a guest's build
    // at the same anchor, also without touching `crews`.
    finish(&mut h, AT);
    h.server.world.places.crews.insert(AT);
    for x in 0..12 {
        h.server.world.set_block(AT.0 + x, Y, AT.2, block::AIR);
    }
    let _ = auto_free(&mut h, 1, &plan, AT);
    h.server.world.places.crews.insert(AT);
    h.server.world_name = "s7-downgrade-world".into();
    h.server.try_save().expect("saved");
    let mut server = crate::server::GameServer::new(1, "s7-downgrade-world".into(), 42);
    server.initial_load_generating(false).expect("reopened");
    let mut back = TestHost::adopt(server);
    back.server.world.pace = 2;
    rungs(&mut back, true);
    assert!(back.server.world.places.crews.contains(&AT), "the restore keeps it: the anchor is valid");
    assert_eq!(next_beat(&mut back, AT), 4, "ACCEPTED LIMIT: the guest's build runs at the crew's pace");
}
