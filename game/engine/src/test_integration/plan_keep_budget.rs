//! Tier 3 S6a step F1b — the keep's share, applied where a build begins (decision 5): the plan's "Budget"
//! group, every test that needs no save and no restore.
//!
//! Both admission sites are driven through the functions the game calls: a seat's Auto start through
//! `plan::start_admitted_build` (what `GameState::choose_auto_build` calls; its wiring is pinned by the
//! local GPU test `game_harness_a_build_that_would_pass_the_keeps_share_cannot_start_and_locks_no_material`),
//! and a commission through `builder::confirm_commission` (the commission window's whole Confirm action: site,
//! admission, lock, fee, attach). Builds finish through the real machine step on a `TestHost`; commissions walk
//! and build through `builder::process_builder_commissions`. The share is injected (`ShareForTest`) from
//! lengths measured here, the engine's own deflated encoding of each award, never through the admission's
//! own cache.
//!
//! A "resumed" build (an anchor that a restore brings back) is first an anchor put into the world directly,
//! and a world resumed awake a role switched from Asleep to Keeps, as entry does; each of those tests then
//! repeats it through a real save and reopen (`plan_keep_save`'s `fresh` / `open_as` / `reopen`: the world is
//! written by `GameServer::try_save` and opened again by `initial_load`, its role fixed before the load).

use super::builder::spawn_builder_at;
use super::plan_keep::{anchor_data, assert_copies, design, generate_village, host, plaque_of};
use super::plan_keep_save::{fresh as fresh_world, open_as, reopen};
use crate::save::WorldsRootGuard;
use crate::block;
use crate::builder::{self, CommissionOrder, CommissionRefusal, CommissionStatus};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::plan::{self, BuildStartError, CapturedCell, PlanData};
use crate::plan_keep::{self, KeepRefusal, KeepRole, ShareForTest};
use crate::plan_wash::washed;
use crate::test_harness::TestHost;
use crate::villager::VillagerComponent;
use crate::world::World;

type Cell = (i32, i32, i32);
const Y: i32 = 64;
const ELSEWHERE: [Cell; 1] = [(1000, 1000, 1000)];
const VILLAGE: Option<(i32, i32)> = Some((0, 0));
const FEE: u32 = 160;

/// A wall 32 wide and 4 high of stone (128 cells), its own self link in its chain: an award that deflates to
/// far less than its store encoding, so a share sized in deflated bytes is passed many times over by the raw
/// ones.
pub(super) fn wall(name: &str) -> PlanData {
    let mut p = design(name, 32);
    p.cells = (0..4u8).flat_map(|ry| (0..32u8).map(move |rx| CapturedCell { rx, ry, rz: 0, block_id: block::STONE, meta: 0 })).collect();
    p.height = 4;
    p.derivation_chain[0].plan_hash = plan::content_hash(&p);
    p
}

/// The length of the bytes a bind of `plan`'s build writes: the engine's own deflated store encoding of its
/// washed body, measured here.
pub(super) fn cost(plan: &PlanData) -> u64 {
    plan_keep::deflate(&plan_keep::encode(&washed(plan))).len() as u64
}

fn kept_total(w: &World) -> u64 {
    w.plan_keep.bodies().map(|(_, b)| b.len() as u64).sum()
}

/// Site `i`: 40 blocks apart along x, clear of each other and of the commission workstations.
pub(super) fn site(i: i32) -> Cell {
    (40 * i, Y, 40)
}

/// A bag with `n` stone.
fn bag(n: u32) -> Inventory {
    let mut inv = Inventory::new();
    let mut left = n;
    while left > 0 {
        let k = left.min(64);
        assert!(inv.add_item(ItemStack::new_block(block::STONE, k as u8)).is_none());
        left -= k;
    }
    inv
}

fn stone(inv: &Inventory) -> u32 {
    plan::inventory_block_count(inv, block::STONE)
}

fn treasury(h: &TestHost) -> u64 {
    h.server.world.village_treasuries.values().sum()
}

/// A stone floor under the footprint of `plan` at `at` and air over it, so a start validates.
fn prepare(h: &mut TestHost, plan: &PlanData, at: Cell) {
    for x in 0..i32::from(plan.width) {
        for z in 0..i32::from(plan.depth) {
            h.set_block(at.0 + x, at.1, at.2 + z, block::STONE);
            for y in 1..=i32::from(plan.height) {
                h.set_block(at.0 + x, at.1 + y, at.2 + z, block::AIR);
            }
        }
    }
}

/// A seat's Auto start, in Survival, quoting what its panel showed: the function `choose_auto_build` calls.
fn auto(h: &mut TestHost, plan: &PlanData, at: Cell, inv: &mut Inventory) -> Result<Cell, BuildStartError> {
    prepare(h, plan, at);
    let quoted = plan::quote_rows(&crate::places::paid_cells(&h.server.world, plan, at, 0));
    let reg = block::BlockRegistry::new();
    let (world, ecs) = (&mut h.server.world, &h.server.ecs);
    plan::start_admitted_build(world, ecs, &reg, "survival", plan.clone(), 0, at, inv, &ELSEWHERE, &quoted)
}

/// A seat's Auto start with a full bag for it; asserts nothing was taken when it is refused.
pub(super) fn try_auto(h: &mut TestHost, plan: &PlanData, at: Cell) -> Result<Cell, BuildStartError> {
    let n = plan.cells.len() as u32;
    let mut inv = bag(n);
    let r = auto(h, plan, at, &mut inv);
    if r.is_err() {
        assert_eq!(stone(&inv), n, "a refused start takes nothing");
        assert!(!h.server.world.construction_anchors.contains_key(&at), "and makes no anchor");
    } else {
        assert_eq!(stone(&inv), 0, "an admitted start locks its stone");
    }
    r
}

/// The commission window's real Confirm, for a Builder spawned 30 blocks from `at`, into `village`.
fn confirm_into(
    h: &mut TestHost,
    plan: &PlanData,
    at: Cell,
    inv: &mut Inventory,
    village: Option<(i32, i32)>,
) -> Result<hecs::Entity, CommissionRefusal> {
    let home = [at.0, Y, at.2 + 30];
    let villager = spawn_builder_at(&mut h.server.ecs, glam::Vec3::new(home[0] as f32 + 0.5, Y as f32, home[2] as f32 + 0.5), home);
    let order = CommissionOrder {
        plan: plan.clone(),
        site: Some([at.0, at.1, at.2]),
        rotations: 0,
        workstation: home,
        village_id: village,
        fee_sats: FEE,
        commissioner_npub: "local-player-0".into(),
        tick: 0,
    };
    let policy = crate::economy::ServerSatsPolicy::bitcoin_enabled_policy();
    builder::confirm_commission(&mut h.server.world, &mut h.server.ecs, villager, order, inv, &policy, true).map(|()| villager)
}

/// A Confirm with a full bag for it; asserts the bag and the treasury are untouched when it is refused.
pub(super) fn try_confirm(h: &mut TestHost, plan: &PlanData, at: Cell) -> Result<hecs::Entity, CommissionRefusal> {
    prepare(h, plan, at);
    let n = plan.cells.len() as u32;
    let mut inv = bag(n);
    let before = treasury(h);
    let r = confirm_into(h, plan, at, &mut inv, VILLAGE);
    if r.is_err() {
        assert_eq!((stone(&inv), treasury(h)), (n, before), "a refused Confirm takes nothing and pays nothing");
    } else {
        assert_eq!((stone(&inv), treasury(h)), (0, before + u64::from(FEE)), "an admitted Confirm locks and pays");
    }
    r
}

pub(super) fn status(h: &TestHost, villager: hecs::Entity) -> Option<CommissionStatus> {
    h.server.ecs.get::<&VillagerComponent>(villager).ok().and_then(|vc| vc.commission.as_ref().map(|c| c.status.clone()))
}

/// Drive the commission lifecycle until `villager`'s commission satisfies `done` (or is cleared, `None`).
pub(super) fn drive(h: &mut TestHost, villager: hecs::Entity, done: impl Fn(Option<&CommissionStatus>) -> bool) {
    for t in 1..20_000 {
        if done(status(h, villager).as_ref()) {
            return;
        }
        builder::process_builder_commissions(&mut h.server.ecs, &mut h.server.world, t, |_| true);
    }
    panic!("the commission never reached the state wanted: {:?}", status(h, villager));
}

/// End a commission before its Builder arrives: its walk times out (the real lifecycle refunds it and clears it).
fn time_out(h: &mut TestHost, villager: hecs::Entity) {
    assert_eq!(status(h, villager), Some(CommissionStatus::PathingToSite));
    builder::process_builder_commissions(&mut h.server.ecs, &mut h.server.world, 10 * builder::PATH_TIMEOUT_TICKS, |_| true);
    assert_eq!(status(h, villager), None, "the commission ended");
}

/// Run the real machine step until the build anchored at `at` is done; its plaque's cell.
fn finish(h: &mut TestHost, plan: &PlanData, at: Cell) -> Cell {
    for _ in 0..5000 {
        if !h.server.world.construction_anchors.contains_key(&at) {
            break;
        }
        h.tick(4);
    }
    assert!(!h.server.world.construction_anchors.contains_key(&at), "the build finished");
    plaque_of(&h.server.world, plan, at).expect("the build has a plaque")
}

/// Refused at both start sites, with nothing taken (each site from the same world).
fn refused_at_both(h: &mut TestHost, plan: &PlanData, at: Cell, what: &str) {
    assert_eq!(try_auto(h, plan, at), Err(BuildStartError::KeepFull), "{what}: auto-build");
    assert_eq!(try_confirm(h, plan, at), Err(CommissionRefusal::KeepFull), "{what}: Confirm");
}

/// Admitted at each start site, each from its own copy of the same starting state (`fresh`).
fn admitted_at_each(fresh: &dyn Fn() -> TestHost, plan: &PlanData, at: Cell, what: &str) {
    assert_eq!(try_auto(&mut fresh(), plan, at), Ok(at), "{what}: auto-build");
    assert!(try_confirm(&mut fresh(), plan, at).is_ok(), "{what}: Confirm");
}

/// The seed-42 village, generated whole; asserts it lies clear of the test sites (row z = 40, x 0 to 400).
fn village(h: &mut TestHost) -> Vec<Cell> {
    let (_, cells) = generate_village(&mut h.server.world);
    assert!(cells.iter().all(|c| (c.2 - 40).abs() > 80 || !(-80..480).contains(&c.0)), "the village is clear of the sites");
    cells
}

// ── Refusals ────────────────────────────────────────────────────────

/// Decision 5 as settled after F1b: a design that is not sound (a legacy Plan with no cells, carried in a bag)
/// is not refused at all. At a keep already full it starts at both sites as it did before S6a, never with
/// `DesignTooLong`; while under way it counts nothing (a keepable design that exactly fills the share still
/// starts beside it); and finishing it binds nothing.
#[test]
fn an_unsound_legacy_plan_starts_as_before_and_binds_nothing() {
    let mut legacy = design("Legacy", 3);
    legacy.cells.clear();
    assert!(!crate::plan_wash::is_sound(&washed(&legacy), crate::plan_wash::blocks()), "the fixture is unsound");
    let b = wall("Valid B");
    let _share = ShareForTest::set(cost(&b));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &legacy, site(0)), Ok(site(0)), "auto-build starts the unsound design");
    assert!(try_confirm(&mut h, &legacy, site(1)).is_ok(), "and Confirm admits it");
    // Under way twice over, it counts nothing: B, which alone fills the share, still starts beside it.
    assert_eq!(try_auto(&mut h, &b, site(2)), Ok(site(2)), "B fills the share beside it");
    assert_eq!(try_auto(&mut h, &wall("Valid C"), site(3)), Err(BuildStartError::KeepFull), "the keep is now full");
    // At the full keep the unsound design still starts at both sites, never refused DesignTooLong.
    assert_eq!(try_auto(&mut h, &legacy, site(4)), Ok(site(4)), "auto-build at a full keep");
    assert!(try_confirm(&mut h, &legacy, site(5)).is_ok(), "Confirm at a full keep");
    let fresh = || {
        let mut h = host();
        assert_eq!(try_auto(&mut h, &legacy, site(0)), Ok(site(0)));
        h
    };
    admitted_at_each(&fresh, &b, site(2), "B beside a pending unsound build");
    // Finishing the unsound build binds nothing and leaves no body.
    let mut h = host();
    assert_eq!(try_auto(&mut h, &legacy, site(0)), Ok(site(0)));
    for _ in 0..50 {
        h.tick(4);
    }
    assert!(!h.server.world.construction_anchors.contains_key(&site(0)), "the unsound build completed");
    assert!(h.server.world.plan_keep.is_empty(), "and bound nothing");
}


#[test]
fn a_build_that_would_pass_the_keeps_share_cannot_start_and_locks_no_material() {
    let (a, b) = (wall("Wall A"), wall("Wall B"));
    // The share is counted in deflated bytes: the raw encoding of either award alone passes this share.
    assert!(plan_keep::encode(&washed(&a)).len() as u64 > cost(&a) + cost(&b), "the fixture compresses");
    let _share = ShareForTest::set(cost(&a) + cost(&b) - 1);
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)), "A fits");
    assert_eq!(try_auto(&mut h, &b, site(1)), Err(BuildStartError::KeepFull), "B would pass the share");
    let words = BuildStartError::KeepFull.keep_words().expect("the keep's words");
    assert_eq!(
        words,
        "This world is keeping as many different designs as it can. Room comes back when a design has no plaque, no build and no place on a shelf."
    );
    assert!(words.contains("plaque") && words.contains("build"), "it names builds under way as well as plaques");
}

#[test]
fn a_design_whose_history_alone_passes_one_mib_is_refused_with_its_own_words_in_an_empty_keep() {
    let mut long = design("Long", 3);
    let own = long.derivation_chain[0].clone();
    long.derivation_chain = (0..16_000u32)
        .map(|i| {
            let mut l = own.clone();
            l.plan_hash = [0; 32];
            l.plan_hash[..4].copy_from_slice(&i.to_le_bytes());
            l
        })
        .chain([own.clone()])
        .collect();
    assert!(crate::plan_wash::encoded_len(&washed(&long)) > crate::plan_wash::MAX_KEEPABLE_BYTES);
    let mut h = host();
    assert!(h.server.world.plan_keep.is_empty(), "an empty keep");
    assert_eq!(try_auto(&mut h, &long, site(0)), Err(BuildStartError::DesignTooLong), "auto-build");
    assert_eq!(try_confirm(&mut h, &long, site(1)), Err(CommissionRefusal::DesignTooLong), "Confirm");
    let words = BuildStartError::DesignTooLong.keep_words().expect("its own words");
    assert_eq!(words, "This design's history is too long to keep, so it cannot be built.");
    assert_eq!(words, KeepRefusal::DesignTooLong.words());
    assert!(!words.contains("Break an old plaque") && !words.contains("plaque"), "never asks for a plaque to go");
}

#[test]
fn a_commission_that_would_pass_it_is_refused_at_confirm_with_the_bag_and_the_treasury_unchanged() {
    let a = wall("Commissioned");
    let n = a.cells.len() as u32;
    for admitted in [true, false] {
        let mut h = host();
        village(&mut h);
        let (&vid, &anchor) = h.server.world.village_anchors.iter().next().expect("a real village");
        let pos = glam::Vec3::new(anchor[0] as f32, anchor[1] as f32, anchor[2] as f32);
        let village = crate::reputation::village_at_position(&h.server.world, pos);
        assert_eq!(village, Some(vid), "the window's own lookup finds it");
        let kept = kept_total(&h.server.world);
        assert!(kept > 0, "its plaques' awards are kept");
        let _share = ShareForTest::set(kept + cost(&a) - u64::from(!admitted));
        let at = site(3);
        prepare(&mut h, &a, at);
        let mut inv = bag(n);
        let before = h.server.world.village_treasuries.get(&vid).copied().unwrap_or(0);
        let r = confirm_into(&mut h, &a, at, &mut inv, village);
        let balance = h.server.world.village_treasuries.get(&vid).copied().unwrap_or(0);
        if admitted {
            let villager = r.expect("admitted");
            assert_eq!((balance, stone(&inv)), (before + u64::from(FEE), 0), "the treasury rises by the fee");
            assert_eq!(status(&h, villager), Some(CommissionStatus::PathingToSite));
        } else {
            assert_eq!(r.err(), Some(CommissionRefusal::KeepFull));
            assert_eq!((balance, stone(&inv)), (before, n), "the balance and the bag are as they were");
        }
    }
}

// ── What holds room ─────────────────────────────────────────────────

#[test]
fn a_commission_that_ends_before_the_builder_arrives_frees_its_share() {
    let (a, b) = (wall("Walked A"), wall("Walked B"));
    let _share = ShareForTest::set(cost(&a) + cost(&b) - 1);
    let mut h = host();
    let villager = try_confirm(&mut h, &a, site(0)).expect("A's commission");
    refused_at_both(&mut h, &b, site(1), "while A's Builder walks");
    time_out(&mut h, villager);
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)), "A ended: B starts");
}

#[test]
fn a_design_already_kept_or_already_under_way_costs_nothing_and_starts() {
    let (a, b, c) = (wall("Kept A"), wall("Pending B"), wall("Other C"));
    // A kept and B under way, admitted with room for exactly the two; then the keep is a byte past its share
    // (as village awards or a build begun asleep can take it), so a restart is admitted only because it adds
    // nothing, not because the sum still fits.
    let _past = ShareForTest::set(cost(&a) + cost(&b) - 1);
    let fresh = || {
        let _room = ShareForTest::set(cost(&a) + cost(&b));
        let mut h = host();
        let _ = try_auto(&mut h, &a, site(0)).expect("A");
        finish(&mut h, &a, site(0));
        let _ = try_auto(&mut h, &b, site(1)).expect("B");
        assert_eq!(kept_total(&h.server.world) + cost(&b), cost(&a) + cost(&b), "the keep is full");
        h
    };
    refused_at_both(&mut fresh(), &c, site(2), "a third design");
    admitted_at_each(&fresh, &a, site(2), "A again: already kept");
    admitted_at_each(&fresh, &b, site(2), "B again: already under way");
}

#[test]
fn an_anchor_whose_column_has_streamed_out_still_holds_its_share() {
    let (a, b, c) = (wall("Far A"), wall("Far B"), wall("Far C"));
    let _share = ShareForTest::set(cost(&a) + cost(&b));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    let _builder = try_confirm(&mut h, &b, site(1)).expect("a Builder on its way to B");
    refused_at_both(&mut h, &c, site(2), "A under way, B walking");
    let (cx, cz) = (site(0).0.div_euclid(16), site(0).2.div_euclid(16));
    for dx in 0..2 {
        assert!(h.server.world.evict_column(cx + dx, cz), "A's columns stream out");
    }
    assert!(!h.server.world.is_column_present_at(site(0).0, site(0).2));
    assert!(h.server.world.construction_anchors.contains_key(&site(0)), "A is still under way");
    refused_at_both(&mut h, &c, site(2), "A's column streamed out");
}

#[test]
fn two_self_builds_under_way_both_hold_their_share() {
    let (a, b, c) = (wall("Self A"), wall("Self B"), wall("Self C"));
    let _share = ShareForTest::set(cost(&a) + cost(&b));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)));
    assert!(h.server.world.plan_keep.is_empty(), "neither has finished");
    refused_at_both(&mut h, &c, site(2), "two self-builds under way");
}

#[test]
fn two_builders_on_their_way_both_hold_their_share() {
    let (a, b, c) = (wall("Walk A"), wall("Walk B"), wall("Walk C"));
    let _share = ShareForTest::set(cost(&a) + cost(&b));
    let mut h = host();
    let va = try_confirm(&mut h, &a, site(0)).expect("A's Builder");
    let vb = try_confirm(&mut h, &b, site(1)).expect("B's Builder");
    assert!(h.server.world.construction_anchors.is_empty() && h.server.world.plan_keep.is_empty(), "no anchor, no plaque");
    assert_eq!((status(&h, va), status(&h, vb)), (Some(CommissionStatus::PathingToSite), Some(CommissionStatus::PathingToSite)));
    refused_at_both(&mut h, &c, site(2), "two Builders walking");
}

// ── Stored lengths that differ from the engine's ────────────────────

/// `plan`'s award in the shortest valid deflate stream any of the compressor's levels writes, when that is
/// shorter than the engine's own bytes: a body "another compressor" stored in fewer bytes, which inflates to the
/// award's exact store encoding (a sound, copyable body, not a damaged one; review of S6a, finding 11 row 1).
fn tighter(plan: &PlanData) -> Option<Box<[u8]>> {
    use std::io::Write;
    let raw = plan_keep::encode(&washed(plan));
    let engine = plan_keep::deflate(&raw).len();
    (0..=9u32)
        .map(|level| {
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(level));
            enc.write_all(&raw).unwrap();
            enc.finish().unwrap()
        })
        .filter(|b| b.len() < engine)
        .min_by_key(Vec::len)
        .map(Vec::into_boxed_slice)
}

/// A wall (`wall`) under a lineage of named ancestors: the first lineage length at which some level of the
/// compressor writes the award in fewer bytes than the engine does, and those bytes, checked to inflate to the
/// award and to pass the purchase's own check of a kept body.
fn tight_wall(name: &str) -> (PlanData, Box<[u8]>) {
    for k in 0..400u32 {
        let mut p = wall(name);
        let own = p.derivation_chain.pop().expect("its own link");
        let ancestor = |i: u32| {
            let mut hash = [0u8; 32];
            for (j, b) in hash.iter_mut().enumerate() {
                *b = (i.wrapping_mul(2_654_435_761).rotate_left(j as u32) & 0x3f) as u8;
            }
            super::plan_keep::link(&format!("Ancestor Number {}", i % 5), hash)
        };
        p.derivation_chain = (0..k).map(ancestor).chain([own]).collect();
        if let Some(short) = tighter(&p) {
            let award = washed(&p);
            let raw = plan_keep::encode(&award);
            assert_eq!(plan_keep::inflate_bounded(&short, raw.len() as u64).as_deref(), Some(&raw[..]), "a valid stream of the award");
            assert_eq!(crate::plan_copy::checked(&short, plan::marker(&award)), Some(award), "a body the purchase accepts");
            return (p, short);
        }
    }
    panic!("no lineage length under 400 compresses tighter at another level");
}

/// The award of `plan` stored, raw deflate with no compression: a valid stream longer than the engine's.
fn longer(plan: &PlanData) -> Box<[u8]> {
    use std::io::Write;
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
    enc.write_all(&plan_keep::encode(&washed(plan))).unwrap();
    enc.finish().unwrap().into_boxed_slice()
}

/// `plan` is kept under its award's marker in `stored` bytes, bound at a standing plaque at `cell`.
fn keep_as(h: &mut TestHost, plan: &PlanData, cell: Cell, stored: Box<[u8]>) {
    let marker = plan::marker(&washed(plan));
    h.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    let keep = &mut h.server.world.plan_keep;
    keep.store_raw(marker, stored);
    keep.bind_raw(cell, plan_keep::PlaquePlan { marker, generated: false });
}

const OLD_PLAQUE: Cell = (-40, Y + 1, -40);

#[test]
fn a_rebuild_of_a_design_stored_in_shorter_bytes_is_charged_the_difference() {
    let (a, short) = tight_wall("Shorter A");
    let old = short.len() as u64;
    assert!(old < cost(&a), "stored in fewer bytes than the engine writes");
    let fresh = || {
        let mut h = host();
        keep_as(&mut h, &a, OLD_PLAQUE, short.clone());
        h
    };
    assert_eq!(crate::plan_copy::body_for(&mut fresh().server.world, OLD_PLAQUE), Ok(washed(&a)), "the stored body copies");
    {
        let _share = ShareForTest::set(old);
        refused_at_both(&mut fresh(), &a, site(0), "only the old length fits");
    }
    let _share = ShareForTest::set(cost(&a));
    admitted_at_each(&fresh, &a, site(0), "room for the difference");
    let mut h = fresh();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    let cell = finish(&mut h, &a, site(0));
    assert_copies(&mut h.server.world, cell, &washed(&a), "the rebuild");
    assert_eq!(kept_total(&h.server.world), cost(&a), "the bind wrote the engine's bytes, within the share");
}

#[test]
fn a_rebuild_under_way_holds_its_growth_against_another_start() {
    let ((a, short), b) = (tight_wall("Growing A"), wall("Growing B"));
    let share = short.len() as u64 + cost(&b);
    let _share = ShareForTest::set(share);
    let fresh = || {
        let mut h = host();
        keep_as(&mut h, &a, OLD_PLAQUE, short.clone());
        h
    };
    // A's rebuild as an anchor, then B at each site.
    let mut h = fresh();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)), "A's rebuild is admitted");
    refused_at_both(&mut h, &b, site(1), "while A's rebuild is an anchor");
    // A's rebuild as a walking commission, then B at each site (the sites swapped).
    let mut h = fresh();
    let _builder = try_confirm(&mut h, &a, site(0)).expect("A's rebuild by commission is admitted");
    refused_at_both(&mut h, &b, site(1), "while A's rebuild walks");
    // The control: with A only kept, B fits beside the stored bytes.
    assert_eq!(try_auto(&mut fresh(), &b, site(1)), Ok(site(1)), "no rebuild under way: B fits");
}

#[test]
fn a_rebuild_that_will_shrink_holds_its_larger_stored_length_until_it_finishes() {
    let (a, b) = (wall("Shrinking A"), wall("Shrinking B"));
    let long = longer(&a);
    assert!(long.len() as u64 > cost(&a));
    let _share = ShareForTest::set(cost(&a) + cost(&b));
    let mut h = host();
    keep_as(&mut h, &a, OLD_PLAQUE, long);
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)), "A's rebuild adds nothing");
    refused_at_both(&mut h, &b, site(1), "while A's rebuild is pending");
    finish(&mut h, &a, site(0));
    assert_eq!(kept_total(&h.server.world), cost(&a), "A rewritten in the engine's bytes");
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)), "the bytes are really free: B starts");
}

#[test]
fn two_captures_of_the_same_cells_under_different_titles_are_two_awards() {
    let (a, b) = (wall("Title One"), wall("Title Two"));
    assert_eq!(a.cells, b.cells);
    assert_eq!(crate::plan_wash::design_hash(&a), crate::plan_wash::design_hash(&b), "one design");
    assert_ne!(plan::marker(&washed(&a)), plan::marker(&washed(&b)), "two awards");
    let _share = ShareForTest::set(cost(&a).max(cost(&b)));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    refused_at_both(&mut h, &b, site(1), "the other title while one is under way");
}

#[test]
fn a_master_and_its_licence_under_way_together_are_charged_once() {
    let master = wall("Mastered");
    assert!(master.is_master);
    let licence = PlanData { is_master: false, ..master.clone() };
    assert_ne!(plan::marker(&master), plan::marker(&licence), "two private markers");
    assert_eq!(plan::marker(&washed(&master)), plan::marker(&washed(&licence)), "one award");
    let other = wall("Unrelated");
    let _share = ShareForTest::set(cost(&master));
    // The Master's commission, then the Licence's auto-build at another site before the Builder arrives.
    let mut h = host();
    let _builder = try_confirm(&mut h, &master, site(0)).expect("the Master's commission");
    assert_eq!(try_auto(&mut h, &licence, site(1)), Ok(site(1)), "the Licence starts too");
    refused_at_both(&mut h, &other, site(2), "a distinct design");
    // The start sites swapped.
    let mut h = host();
    assert_eq!(try_auto(&mut h, &licence, site(1)), Ok(site(1)), "the Licence's auto-build");
    assert!(try_confirm(&mut h, &master, site(0)).is_ok(), "the Master's commission starts too");
    refused_at_both(&mut h, &other, site(2), "a distinct design, swapped");
}

#[test]
fn breaking_a_plaque_makes_room_for_the_refused_build() {
    let (a, b) = (wall("Broken A"), wall("After B"));
    let _share = ShareForTest::set(cost(&a).max(cost(&b)));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    let cell = finish(&mut h, &a, site(0));
    refused_at_both(&mut h, &b, site(1), "A's plaque stands");
    let _ = h.break_held(cell);
    assert!(h.server.world.plan_keep.is_empty(), "its last plaque broken, A's body goes");
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)), "B starts");
}

#[test]
fn a_commission_on_its_way_holds_its_share_against_a_self_build() {
    let (a, b) = (wall("Walking A"), wall("Seat B"));
    let _share = ShareForTest::set(cost(&a).max(cost(&b)));
    let mut h = host();
    let villager = try_confirm(&mut h, &a, site(0)).expect("A takes the last of the share");
    assert_eq!(try_auto(&mut h, &b, site(1)), Err(BuildStartError::KeepFull), "the seat's start is refused");
    time_out(&mut h, villager);
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)), "A ended: B starts");
}

#[test]
fn a_builder_walking_home_holds_no_room() {
    let (a, b) = (wall("Homeward A"), wall("Next B"));
    let _share = ShareForTest::set(cost(&a).max(cost(&b)));
    let fresh = || {
        let mut h = host();
        let villager = try_confirm(&mut h, &a, site(0)).expect("A's commission");
        // The Builder walks to its site, builds, and turns for home.
        drive(&mut h, villager, |s| matches!(s, Some(CommissionStatus::Returning)));
        let cell = plaque_of(&h.server.world, &a, site(0)).expect("A's plaque");
        assert_copies(&mut h.server.world, cell, &washed(&a), "the commissioned build");
        let _ = h.break_held(cell);
        assert_eq!(status(&h, villager), Some(CommissionStatus::Returning), "still walking home");
        h
    };
    admitted_at_each(&fresh, &b, site(1), "a Builder walking home");
}

#[test]
fn a_commissioned_anchor_holds_room_only_while_its_builder_lives() {
    // In-memory leg: the Builder's commission is removed as a reopen removes it (a save carries no Builders);
    // the real reopen is step F2's.
    let (a, b) = (wall("Builder A"), wall("Seat B"));
    let _share = ShareForTest::set(cost(&a).max(cost(&b)));
    let fresh = |live: bool| {
        let mut h = host();
        let villager = try_confirm(&mut h, &a, site(0)).expect("A's commission");
        drive(&mut h, villager, |s| matches!(s, Some(CommissionStatus::Building { .. })));
        let anchor = &h.server.world.construction_anchors[&site(0)];
        assert!(anchor.builder_credit.is_some(), "the Builder has made its anchor");
        if !live {
            h.server.ecs.despawn(villager).unwrap();
        }
        h
    };
    refused_at_both(&mut fresh(true), &b, site(1), "A's commission is live");
    admitted_at_each(&|| fresh(false), &b, site(1), "A's anchor has no Builder");

    // The real reopen: the world is saved once Builder A has made its anchor. A save carries no ordinary
    // villager (`GameServer::initial_load` restores tamed pets only), so the reopened anchor has no Builder.
    let _g = WorldsRootGuard::new("keep-budget-builder-reopen");
    let mut h = fresh_world("w");
    let villager = try_confirm(&mut h, &a, site(0)).expect("A's commission");
    drive(&mut h, villager, |s| matches!(s, Some(CommissionStatus::Building { .. })));
    assert!(h.server.world.construction_anchors[&site(0)].builder_credit.is_some(), "the Builder has made its anchor");
    refused_at_both(&mut h, &b, site(1), "A's commission is live in the saved session");
    h.server.try_save().unwrap();
    drop(h);
    let probe = reopen("w");
    assert!(probe.server.world.construction_anchors[&site(0)].builder_credit.is_some(), "A's anchor came back");
    let live = probe.server.ecs.query::<&VillagerComponent>().iter().filter(|(_, v)| v.commission.is_some()).count();
    assert_eq!(live, 0, "with no Builder");
    drop(probe);
    admitted_at_each(&|| reopen("w"), &b, site(1), "after a real reopen");
}

#[test]
fn an_old_anchor_that_will_bind_nothing_holds_no_room() {
    let b = wall("Valid B");
    let _share = ShareForTest::set(cost(&b));
    let mut empty = design("Legacy", 3);
    empty.cells.clear();
    for loaded in [true, false] {
        let fresh = || {
            let mut h = host();
            let old = site(5);
            h.set_block(old.0, old.1, old.2, block::STONE);
            h.server.world.construction_anchors.insert(old, anchor_data(empty.clone(), old));
            if !loaded {
                assert!(h.server.world.evict_column(old.0.div_euclid(16), old.2.div_euclid(16)));
            }
            h
        };
        admitted_at_each(&fresh, &b, site(1), &format!("the zero-cell anchor pending (loaded: {loaded})"));
    }
    // Finishing the old anchor adds no body.
    let mut h = host();
    let old = site(5);
    h.set_block(old.0, old.1, old.2, block::STONE);
    h.server.world.construction_anchors.insert(old, anchor_data(empty, old));
    for _ in 0..50 {
        h.tick(4);
    }
    assert!(!h.server.world.construction_anchors.contains_key(&old), "the old anchor completed");
    assert!(h.server.world.plan_keep.is_empty(), "and bound nothing");
}

// ── Binding never refuses ───────────────────────────────────────────

#[test]
fn every_plaque_installed_at_a_full_keep_has_its_plan() {
    let walls: Vec<PlanData> = (0..4).map(|i| wall(&format!("Full {i}"))).collect();
    let _share = ShareForTest::set(walls.iter().map(cost).sum());
    let mut h = host();
    for (i, w) in walls.iter().enumerate() {
        assert_eq!(try_auto(&mut h, w, site(i as i32)), Ok(site(i as i32)), "{i} fits");
    }
    assert_eq!(try_auto(&mut h, &wall("One Too Many"), site(9)), Err(BuildStartError::KeepFull), "the share is full");
    for (i, w) in walls.iter().enumerate() {
        let cell = finish(&mut h, w, site(i as i32));
        assert_copies(&mut h.server.world, cell, &washed(w), &format!("build {i}"));
    }
    assert_eq!(kept_total(&h.server.world), walls.iter().map(cost).sum::<u64>());
}

#[test]
fn a_first_village_award_binds_while_builds_under_way_fill_the_share() {
    let (a, b) = (wall("Filling A"), wall("Filling B"));
    let _share = ShareForTest::set(cost(&a) + cost(&b));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)));
    let cells = village(&mut h);
    for &cell in &cells {
        let binding = h.server.world.plan_keep.binding(cell).expect("each village plaque is bound");
        assert!(binding.generated);
        assert!(crate::plan_copy::body_for(&mut h.server.world, cell).is_ok(), "and copies");
    }
    assert!(kept_total(&h.server.world) > 0, "the awards are kept beside the two builds' share");
    for (p, at) in [(&a, site(0)), (&b, site(1))] {
        let cell = finish(&mut h, p, at);
        assert_copies(&mut h.server.world, cell, &washed(p), "a build admitted before the village");
    }
}

#[test]
fn a_start_that_adds_nothing_is_allowed_when_village_awards_have_taken_the_keep_past_its_share() {
    let (a, b) = (wall("Before A"), wall("Distinct B"));
    let _share = ShareForTest::set(cost(&a));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    finish(&mut h, &a, site(0));
    village(&mut h);
    assert!(kept_total(&h.server.world) > cost(&a), "village awards took the keep past its share");
    assert_eq!(try_auto(&mut h, &a, site(1)), Ok(site(1)), "A again adds nothing");
    assert_eq!(try_confirm(&mut h, &a, site(2)).map(|_| ()), Ok(()), "A again by commission");
    refused_at_both(&mut h, &b, site(3), "a distinct design");
}

// ── Resumed builds (in memory, then through a real reopen) ──────────

#[test]
fn a_build_started_asleep_at_a_full_keep_and_resumed_awake_counts_binds_and_keeps_others_out() {
    let (a, b, c) = (wall("Kept Before"), wall("Started Asleep"), wall("Kept Out"));
    let _share = ShareForTest::set(cost(&a));
    let mut h = host();
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    finish(&mut h, &a, site(0));
    // Asleep (a two-world host): admission is not asked, so B starts at a full keep.
    h.server.world.plan_keep.set_role(KeepRole::Asleep);
    assert_eq!(try_auto(&mut h, &b, site(1)), Ok(site(1)), "asleep: not asked");
    // Resumed awake: B counts against the share at once, keeps a distinct design out, and binds when done.
    h.server.world.plan_keep.set_role(KeepRole::Keeps);
    refused_at_both(&mut h, &c, site(2), "B resumed under way");
    let cell = finish(&mut h, &b, site(1));
    assert_copies(&mut h.server.world, cell, &washed(&b), "the resumed build");
    refused_at_both(&mut h, &c, site(2), "B finished: its plaque holds its room");

    // The real legs: B is started in a world opened asleep (as a two-world host's owning server opens it),
    // that world is saved, and it is opened again awake.
    let _g = WorldsRootGuard::new("keep-budget-asleep-reopen");
    let mut h = fresh_world("w");
    assert_eq!(try_auto(&mut h, &a, site(0)), Ok(site(0)));
    finish(&mut h, &a, site(0));
    h.server.try_save().unwrap();
    drop(h);
    let mut asleep = open_as("w", KeepRole::Asleep);
    assert_eq!(try_auto(&mut asleep, &b, site(1)), Ok(site(1)), "opened asleep: not asked");
    asleep.server.try_save().unwrap();
    drop(asleep);
    let mut back = reopen("w");
    assert!(back.server.world.construction_anchors.contains_key(&site(1)), "B came back under way");
    refused_at_both(&mut back, &c, site(2), "B resumed by a real reopen");
    let cell = finish(&mut back, &b, site(1));
    assert_copies(&mut back.server.world, cell, &washed(&b), "the resumed build, after a reopen");
    refused_at_both(&mut back, &c, site(2), "B finished after a reopen");
}

#[test]
fn a_resumed_build_holds_its_share_before_it_finishes() {
    let (a, b) = (wall("Resumed A"), wall("Candidate B"));
    let _share = ShareForTest::set(cost(&b));
    let fresh = |cancelled: bool| {
        let mut h = host();
        prepare(&mut h, &a, site(0));
        h.server.world.construction_anchors.insert(site(0), anchor_data(a.clone(), site(0)));
        if cancelled {
            let mut inv = Inventory::new();
            plan::cancel_build(&mut h.server.world, site(0), &mut inv);
        }
        h
    };
    refused_at_both(&mut fresh(false), &b, site(1), "A resumed and under way");
    admitted_at_each(&|| fresh(true), &b, site(1), "A cancelled");

    // The real leg: A's anchor is saved under way and brought back by a reopen.
    let _g = WorldsRootGuard::new("keep-budget-resumed-reopen");
    let mut h = fresh_world("w");
    prepare(&mut h, &a, site(0));
    h.server.world.construction_anchors.insert(site(0), anchor_data(a.clone(), site(0)));
    h.server.try_save().unwrap();
    drop(h);
    let mut back = reopen("w");
    assert!(back.server.world.construction_anchors.contains_key(&site(0)), "A came back under way");
    refused_at_both(&mut back, &b, site(1), "A resumed by a real reopen");
    let cancelled = || {
        let mut h = reopen("w");
        let mut inv = Inventory::new();
        let _ = plan::cancel_build(&mut h.server.world, site(0), &mut inv);
        h
    };
    admitted_at_each(&cancelled, &b, site(1), "A cancelled after the reopen");
}

/// Review of S6a, finding 9 — admission's cache is the session's (decision 5): every design examined in a
/// world, a refused one included, is cached in that world's keep; a second world starts with an empty cache,
/// and leaving the world (`World::clear`, where the keep is cleared) empties it.
#[test]
fn the_admission_cache_belongs_to_the_session() {
    let mut w = World::new();
    let ecs = hecs::World::new();
    let _share = ShareForTest::set(1);
    assert_eq!(plan_keep::would_fit(&w, &ecs, &wall("Cached Wall")), Err(KeepRefusal::KeepFull), "refused");
    let _ = plan_keep::would_fit(&w, &ecs, &design("Cached Design", 3));
    assert_eq!(w.plan_keep.cached_costs(), 2, "both examined designs are cached, the refused one too");
    let second = World::new();
    assert_eq!(second.plan_keep.cached_costs(), 0, "a second world starts with an empty cache");
    w.clear();
    assert_eq!(w.plan_keep.cached_costs(), 0, "leaving the world empties it");
}
