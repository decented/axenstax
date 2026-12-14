//! Tier 3 S9-4 — a Great Work's stage builds and its Build step (plan §S9-4; Spec W §3.4): the stage anchor's life
//! (start, the crew, Stop, the stone broken, a save and a restore), the settled-cell cost at the quote, the stamp and
//! the restore, the Build step scan (epoch, budget, loading, the index), and the Laid tally.

use crate::authorship::AuthorKey;
use crate::block::{self, BlockId, BlockRegistry};
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::places::state::{Cell, PlaceKey, RungState, Stage, FULL};
use crate::plan::{self, BuildStartError, PlacementCheck, PlacementRule};
use crate::save::{self, WorldsRootGuard};
use crate::works::build::{self, StageStart, StartRefusal, StopRefusal, DEED_LAID, SCAN_BUDGET};
use crate::works::pick::{self, Actor, Request};
use crate::works::state::{WorkKey, LAID_CAP};
use crate::works::{def, keys, testing};
use crate::world::World;

/// Persona A (seat 0), another persona B, a third C, the owner O.
pub(super) const A: [u8; 32] = [0xA1; 32];
pub(super) const B: [u8; 32] = [0xB2; 32];
pub(super) const C: [u8; 32] = [0xC3; 32];
pub(super) const O: [u8; 32] = [0x0C; 32];
pub(super) const BASE: i32 = crate::biome::SEA_LEVEL + 12;
pub(crate) const PLACE: PlaceKey = PlaceKey::new(0, 0);
pub(crate) const STONE: Cell = (8, BASE, 8);
/// The footing's stage anchor: the stone plus the stage offset (-6, 0, -6), one below (a stamp writes one above).
pub(crate) const ANCHOR: Cell = (2, BASE - 1, 2);

pub(crate) fn npub(k: [u8; 32]) -> String {
    crate::works::state::npub_of(&k)
}

pub(crate) fn person(k: [u8; 32]) -> WorkKey {
    WorkKey::Npub(npub(k))
}

pub(crate) fn lighthouse() -> &'static def::WorkDef {
    def::work(def::LIGHTHOUSE).expect("the Lighthouse")
}

/// Every chunk of the box `min ..= max`, live (an empty one where none is).
pub(crate) fn fill_chunks(w: &mut World, min: Cell, max: Cell) {
    for cx in min.0.div_euclid(16)..=max.0.div_euclid(16) {
        for cy in min.1.div_euclid(16)..=max.1.div_euclid(16) {
            for cz in min.2.div_euclid(16)..=max.2.div_euclid(16) {
                if !w.has_chunk(cx, cy, cz) {
                    w.insert_chunk(cx, cy, cz, crate::chunk::Chunk::new());
                }
            }
        }
    }
}

/// A Town at `key` (its Hearth in a corner of its own column) whose people are `members`.
pub(crate) fn town(w: &mut World, key: PlaceKey, members: &[AuthorKey]) {
    let hearth = (key.cx * 16 + 1, 70, key.cz * 16 + 1);
    w.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    w.places.found_hearth(key, members.first().cloned(), hearth, 0).expect("founded");
    let p = w.places.places.get_mut(&key).unwrap();
    for k in members.iter().skip(1) {
        p.members.insert(k.clone(), crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() });
    }
    for r in &mut p.rungs {
        *r = RungState { progress: FULL, plentiful: true };
    }
    assert_eq!(p.stage(), Stage::Town);
}

/// The Town at `PLACE` alive, so its boons stand: the crew, and Stone free (a Town's Stone rung is plentiful).
/// Without it the Town grants nothing, every cell is paid for and a build stamps two cells a tick.
pub(crate) fn alive(w: &mut World) {
    let p = w.places.places.get_mut(&PLACE).unwrap();
    p.life = 800;
    p.life_known = true;
    p.was_alive = true;
    assert!(p.alive());
}

/// A flat site for the Lighthouse at `stone` (ground under the footprint and the ring, every chunk of the Work's
/// volume live), the stone set, and a Town at `place` whose people are seats 0 and 1.
pub(crate) fn site_at(w: &mut World, stone: Cell, place: PlaceKey) {
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            w.set_block(x, stone.1 - 1, z, block::STONE);
        }
    }
    fill_chunks(w, (stone.0 - 12, stone.1 - 1, stone.2 - 12), (stone.0 + 12, stone.1 + 40, stone.2 + 12));
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    town(w, place, &[AuthorKey::Local(0), AuthorKey::Local(1)]);
}

pub(super) fn site_world() -> World {
    let mut w = World::new();
    w.pace = 2;
    site_at(&mut w, STONE, PLACE);
    w
}

pub(crate) fn actor(seat: u8, persona: Option<[u8; 32]>) -> Actor {
    Actor { key: keys::local(usize::from(seat), persona), standing: AuthorKey::Local(seat) }
}

/// The Lighthouse chosen at `STONE` by the home credit (seat 0, signed out): an unbound home credit, "Chose it" for Home.
pub(super) fn picked() -> (World, usize) {
    let mut w = site_world();
    let at = pick::pick(&mut w, &BlockRegistry::new(), &actor(0, None), &Request { id: def::LIGHTHOUSE, stone: STONE, owner: None, tick: 400, day: 3 })
        .expect("picked");
    (w, at)
}

pub(super) fn row(w: &World) -> crate::works::state::SavedWork {
    w.works.get(w.works.at_stone(STONE).expect("the Work")).unwrap().clone()
}

/// A bag of `cobble` cobblestone and `glass` glass.
pub(super) fn bag(cobble: u32, glass: u32) -> Inventory {
    let mut inv = Inventory::new();
    for (b, mut n) in [(block::COBBLESTONE, cobble), (block::GLASS, glass)] {
        while n > 0 {
            let k = n.min(64);
            assert!(inv.add_item(ItemStack::new_block(b, k as u8)).is_none(), "the bag holds it");
            n -= k;
        }
    }
    inv
}

pub(super) fn held(inv: &Inventory, b: BlockId) -> u32 {
    plan::inventory_block_count(inv, b)
}

pub(crate) fn locked(w: &World, anchor: Cell, b: BlockId) -> u32 {
    w.construction_anchors.get(&anchor).map_or(0, |d| {
        d.locked_materials.iter().filter(|s| s.item == Item::Block(b)).map(|s| u32::from(s.count)).sum()
    })
}

pub(super) fn ground(ecs: &hecs::World, b: BlockId) -> u32 {
    ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == Item::Block(b)).map(|(_, e)| u32::from(e.stack.count)).sum()
}

/// Start the stage build at the quote the window would show, as `who`, with `owner` the world's saved owner.
pub(super) fn start_as(w: &mut World, who: &Actor, inv: &mut Inventory, owner: Option<[u8; 32]>) -> Result<Cell, StartRefusal> {
    let q = build::stage_quote(w, STONE).expect("a Build step");
    build::start_stage_build(w, &BlockRegistry::new(), who, inv, &StageStart { stone: STONE, mode: "survival", quoted: &q, positions: &[], owner: owner.map(npub) })
}

/// One run of the shared machines step (the sweep that stamps every anchor, on every path).
pub(super) fn machine_step(w: &mut World, ecs: &mut hecs::World, tick: u64) {
    let (mut water, mut lava, mut fire) = (crate::water::WaterSystem::new(), crate::lava::LavaSystem::new(), crate::fire::FireSystem::new());
    let registry = BlockRegistry::new();
    let mut ctx = crate::block_machines::MachineCtx { world: w, ecs, water: &mut water, lava: &mut lava, fire: &mut fire, registry: &registry, tick };
    let mut batch = crate::sim_machines::MachineBatch::reserve(true).unwrap();
    crate::sim_machines::step(
        &mut ctx,
        crate::sim_machines::MachineRules { raining: false, seed: 42, can_detonate: false, mode: crate::play_mode::PlayMode::Survival },
        &crate::sim_machines::LocalMachineState::default(),
        &mut batch,
        &mut Vec::new(),
        |_, _| {},
    );
}

/// Machine steps until the anchor at `anchor` is gone (at most `limit`).
pub(super) fn run_build(w: &mut World, ecs: &mut hecs::World, anchor: Cell, limit: u64) {
    for tick in 0..limit {
        if !w.construction_anchors.contains_key(&anchor) {
            return;
        }
        machine_step(w, ecs, tick);
    }
    assert!(!w.construction_anchors.contains_key(&anchor), "the build finished within {limit} steps");
}

/// `n` works-phase beats from tick `from` (the production entry; the scan is in it).
pub(crate) fn beats(w: &mut World, from: u64, n: u64) -> u64 {
    for k in 0..n {
        crate::works::phase::run(w, from + k * 20);
    }
    from + n * 20
}

/// The footing's Build cells, in stamp order.
fn footing_cells(w: &World) -> Vec<(Cell, BlockId)> {
    build::build_cells(lighthouse(), &row(w)).expect("a Build step").2
}

/// Lay every Build cell of the stage under way by hand (`World::set_block`, placed), except `skip`.
pub(crate) fn lay_all(w: &mut World, skip: &[Cell]) {
    for (c, b) in build::build_cells(lighthouse(), &row(w)).unwrap().2 {
        if !skip.contains(&c) {
            w.set_block(c.0, c.1, c.2, b);
            w.set_placed(c.0, c.1, c.2, true);
        }
    }
}

fn laid_deeds(w: &World, stage: u8) -> Vec<WorkKey> {
    row(w).deeds.iter().filter(|d| d.0 == DEED_LAID && d.1 == stage).map(|d| d.2.clone()).collect()
}

/// The cells of the box `min ..= max` holding `b`.
pub(super) fn count_in(w: &World, min: Cell, max: Cell, b: BlockId) -> usize {
    let mut n = 0;
    for x in min.0..=max.0 {
        for y in min.1..=max.1 {
            for z in min.2..=max.2 {
                n += usize::from(w.get_block(x, y, z) == b);
            }
        }
    }
    n
}

// ── The stage anchor's life ─────────────────────────────────────────────────────────────────

#[test]
fn a_member_starts_a_stage_build_and_the_crew_raises_it_at_four() {
    let (mut w, _) = picked();
    // A seat that is not one of the place's people is refused before anything is taken.
    let mut inv = bag(545, 2);
    assert_eq!(start_as(&mut w, &actor(2, None), &mut inv, None), Err(StartRefusal::NotAMember));
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), (545, 2), "nothing taken");
    // It says how people join the place (the standing deeds), as the choice of a Work does, whole on a joined window.
    for (line, what) in [(StartRefusal::NotAMember.line(), "start a stage"), (crate::works::site::SiteRefusal::NotMember.line(), "choose a Great Work")] {
        assert!(line.starts_with(&format!("Only people of this place can {what}. ")), "{line}");
        assert!(["build", "plant", "shelf", "Feast"].iter().all(|deed| line.contains(deed)), "{line}");
        assert!(line.len() <= crate::works_wire::LINE_LEN, "{line}");
    }
    // A member starts it: the anchor at the stage's own place, the lock taken, the starter recorded.
    let anchor = start_as(&mut w, &actor(1, None), &mut inv, None).expect("started");
    assert_eq!(anchor, ANCHOR);
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), (2, 0), "543 cobblestone and 2 glass locked");
    assert_eq!((locked(&w, anchor, block::COBBLESTONE), locked(&w, anchor, block::GLASS)), (543, 2));
    let r = row(&w);
    assert_eq!(r.stage_anchor, Some(ANCHOR));
    assert_eq!(r.stage_starter, Some(WorkKey::Seat(1)), "the participant");
    assert_eq!(w.authors.starter(ANCHOR), Some(&AuthorKey::Local(1)), "the anchor's starter, as any member's build");
    assert!(build::is_work_anchor(&w, ANCHOR));
    // A second start while it is under way is refused.
    assert_eq!(start_as(&mut w, &actor(0, None), &mut bag(545, 2), None), Err(StartRefusal::UnderWay));
    // A Town that is not alive grants no crew: two cells a tick, each paid from the lock.
    let step = plan::tick_build_reporting(&mut w, ANCHOR);
    assert!(!step.crew);
    assert_eq!(step.placed.len(), plan::BLOCKS_PER_BUILD_TICK);
    assert_eq!(locked(&w, ANCHOR, block::COBBLESTONE), 541, "two units spent on two stamps");
    // In a living Town the crew raises it four cells a beat, and its Stone is free: only the glass is locked.
    let (mut w, _) = picked();
    alive(&mut w);
    let mut inv = bag(545, 2);
    assert_eq!(build::stage_quote(&w, STONE), Some(vec![(block::GLASS, 2)]));
    start_as(&mut w, &actor(1, None), &mut inv, None).expect("started");
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), (545, 0));
    let step = plan::tick_build_reporting(&mut w, ANCHOR);
    assert!(step.crew, "the place's crew");
    assert_eq!(step.placed.len(), crate::places::crews::CREW_CELLS_PER_BEAT);
    assert_eq!(step.placed.len(), 4);
    // A proven persona starting it on an unowned world is the participant, and binds the home credit to itself.
    let (mut w, _) = picked();
    start_as(&mut w, &actor(0, Some(A)), &mut bag(545, 2), None).unwrap();
    let r = row(&w);
    assert_eq!((r.stage_starter.clone(), r.home_as.clone()), (Some(person(A)), Some(person(A))));
    assert_eq!(r.deeds, vec![(pick::DEED_CHOSE, 0, person(A))], "the home credit's Chose it is A's now");
}

/// F1, F2 — the window's start and Stop run inside the seat's sign-in check against what the window was opened on.
#[test]
fn a_stale_window_or_another_sign_in_cannot_start_or_stop() {
    use crate::works::holder::Holder;
    let reg = BlockRegistry::new();
    let (mut w, _) = picked();
    let _g = crate::persona_bound::bound_as(1, Some(A));
    let holder = Holder::open(&w, 0, STONE, 1, 0);
    let q = build::stage_quote(&w, STONE).unwrap();
    let s = StageStart { stone: STONE, mode: "survival", quoted: &q, positions: &[], owner: None };
    // The row changed since the opening (a hand laid a cell elsewhere in it): look again, nothing taken.
    w.works.grow(0, |r| r.laid.push((person(C), vec![(0, BASE + 30, 0)])));
    let mut inv = bag(545, 2);
    assert_eq!(build::commit_start_local(&mut w, &reg, 0, &holder, &mut inv, &s), Err(StartRefusal::LookAgain));
    assert_eq!(held(&inv, block::COBBLESTONE), 545);
    // Another sign-in at seat 0 since the opening: refused.
    let holder = Holder::open(&w, 0, STONE, 2, 0);
    crate::persona_bound::rebind(2, Some(B));
    assert_eq!(build::commit_start_local(&mut w, &reg, 0, &holder, &mut inv, &s), Err(StartRefusal::SignedIn));
    assert_eq!(StartRefusal::SignedIn.line(), "You signed in as someone else. Open it again.");
    // The current one starts it, as itself.
    let holder = Holder::open(&w, 0, STONE, 3, 0);
    build::commit_start_local(&mut w, &reg, 0, &holder, &mut inv, &s).expect("B starts it");
    assert_eq!(row(&w).stage_starter, Some(person(B)));
    // Stop: a stale window looks again; another sign-in is refused; B's own window stops it.
    let stale = Holder::open(&w, 0, STONE, 4, 0);
    w.works.grow(0, |r| r.laid.push((person(A), vec![(1, BASE + 30, 0)])));
    assert_eq!(build::commit_stop_local(&mut w, 0, &stale, &mut inv), Err(StopRefusal::LookAgain));
    let holder = Holder::open(&w, 0, STONE, 5, 0);
    crate::persona_bound::rebind(3, Some(A));
    assert_eq!(build::commit_stop_local(&mut w, 0, &holder, &mut inv), Err(StopRefusal::SignedIn));
    crate::persona_bound::rebind(4, Some(B));
    let holder = Holder::open(&w, 0, STONE, 6, 0);
    assert!(build::commit_stop_local(&mut w, 0, &holder, &mut inv).is_ok(), "B stops its own build");
}

#[test]
fn a_stage_build_keeps_the_quote_lock_and_price_changed_refusal() {
    let (mut w, _) = picked();
    let q0 = build::stage_quote(&w, STONE).unwrap();
    assert_eq!(q0, vec![(block::COBBLESTONE, 543), (block::GLASS, 2)]);
    // Someone lays one by hand: the quote is lower, and a start at the old quote is refused with the new one,
    // the bag and the world untouched.
    let (c, b) = footing_cells(&w)[10];
    w.set_block(c.0, c.1, c.2, b);
    w.set_placed(c.0, c.1, c.2, true);
    let q1 = build::stage_quote(&w, STONE).unwrap();
    assert_eq!(q1, vec![(block::COBBLESTONE, 542), (block::GLASS, 2)]);
    let mut inv = bag(545, 2);
    let s = StageStart { stone: STONE, mode: "survival", quoted: &q0, positions: &[], owner: None };
    let out = build::start_stage_build(&mut w, &BlockRegistry::new(), &actor(1, None), &mut inv, &s);
    assert_eq!(out, Err(StartRefusal::Start(BuildStartError::PriceChanged(q1.clone()))));
    assert_eq!(StartRefusal::Start(BuildStartError::PriceChanged(q1.clone())).line(), "The price has changed. Look again.");
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), (545, 2), "nothing taken");
    assert!(w.construction_anchors.is_empty() && row(&w).stage_anchor.is_none(), "no anchor");
    // At the quote shown now, the lock is exactly it.
    let s = StageStart { stone: STONE, mode: "survival", quoted: &q1, positions: &[], owner: None };
    build::start_stage_build(&mut w, &BlockRegistry::new(), &actor(1, None), &mut inv, &s).expect("started");
    assert_eq!((locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS)), (542, 2));
    assert_eq!(held(&inv, block::COBBLESTONE), 3);
    // Short of materials: refused, nothing taken.
    let (mut w2, _) = picked();
    let mut short = bag(100, 2);
    assert!(matches!(start_as(&mut w2, &actor(1, None), &mut short, None), Err(StartRefusal::Start(BuildStartError::MissingMaterials(..)))));
    assert_eq!(held(&short, block::COBBLESTONE), 100);
}

#[test]
fn a_stage_build_refuses_an_unloaded_chunk_an_anchor_collision_and_a_body_inside() {
    let reg = BlockRegistry::new();
    let footing = def::stage_plan("lighthouse_footing").unwrap();
    // The Work rule asks no flat foundation (the stage stands on what is below); the ordinary rule does.
    let (mut w, _) = picked();
    w.set_block(ANCHOR.0, ANCHOR.1, ANCHOR.2 + 4, block::AIR);
    assert_eq!(plan::validate_placement_for(&w, &reg, &footing, ANCHOR, 0, &[], PlacementRule::Flat), PlacementCheck::NotFlat);
    assert_eq!(plan::validate_placement_for(&w, &reg, &footing, ANCHOR, 0, &[], PlacementRule::Work), PlacementCheck::Valid);
    // A cell holding something other than its planned block is in the way under either rule.
    let (c, _) = footing_cells(&w)[0];
    w.set_block(c.0, c.1, c.2, block::GLASS);
    assert_eq!(plan::validate_placement_for(&w, &reg, &footing, ANCHOR, 0, &[], PlacementRule::Work), PlacementCheck::VolumeOccupied);
    w.set_block(c.0, c.1, c.2, block::AIR);
    // An unloaded column under the stage volume. (A single absent section of a loaded column is open air,
    // not unloaded: the engine unloads whole columns, and stores no all-air section; `plan::section_loaded`,
    // device check 2026-12-11.)
    let mut inv = bag(545, 2);
    for cy in 0..=crate::world::MAX_CHUNK_Y {
        w.remove_chunk(0, cy, 0);
    }
    assert_eq!(start_as(&mut w, &actor(1, None), &mut inv, None), Err(StartRefusal::Start(BuildStartError::Placement(PlacementCheck::ChunksMissing))));
    assert_eq!(held(&inv, block::COBBLESTONE), 545, "nothing taken");
    // An anchor already there (another build at the same cell).
    let (mut w, _) = picked();
    plan::start_build_for(&mut w, &reg, "creative", footing.clone(), 0, ANCHOR, &mut Inventory::new(), &[], PlacementRule::Work).unwrap();
    assert_eq!(start_as(&mut w, &actor(1, None), &mut inv, None), Err(StartRefusal::Start(BuildStartError::Placement(PlacementCheck::BuildUnderway))));
    assert_eq!(held(&inv, block::COBBLESTONE), 545, "nothing taken");
    assert_eq!(row(&w).stage_anchor, None, "the other build is not the Work's");
    // A body inside.
    let (mut w, _) = picked();
    let (c, _) = footing_cells(&w)[0];
    let q = build::stage_quote(&w, STONE).unwrap();
    let s = StageStart { stone: STONE, mode: "survival", quoted: &q, positions: &[c], owner: None };
    assert_eq!(
        build::start_stage_build(&mut w, &reg, &actor(1, None), &mut inv, &s),
        Err(StartRefusal::Start(BuildStartError::Placement(PlacementCheck::PlayerInside)))
    );
    assert_eq!(held(&inv, block::COBBLESTONE), 545, "nothing taken");
}

#[test]
fn a_stage_build_completes_with_no_plaque_no_design_count_and_no_keep_binding() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    run_build(&mut w, &mut ecs, ANCHOR, 400);
    let footing = def::stage_plan("lighthouse_footing").unwrap();
    let (min, max) = ((2, BASE, 2), (14, BASE + 7, 14));
    assert_eq!(count_in(&w, min, max, block::COBBLESTONE), 543, "the footing stands");
    assert_eq!(count_in(&w, (-4, BASE - 1, -4), (20, BASE + 40, 20), block::ARCHITECT_PLAQUE), 0, "no plaque");
    assert!(w.architect_plaques.is_empty(), "no plaque row");
    assert_eq!(w.plan_builds.counts(&crate::plan_builds::build_key(&footing)).built, 0, "no design count");
    assert_eq!(w.plan_keep.bindings().count(), 0, "no keep binding");
    assert_eq!(ground(&ecs, block::COBBLESTONE) + ground(&ecs, block::GLASS), 0, "every locked unit was used");
    let r = row(&w);
    assert_eq!(r.stage_anchor, None, "the anchor is gone");
    assert_eq!(r.stage_starter, Some(WorkKey::Seat(1)), "the starter stays until the step completes");
    assert_eq!((r.stage, r.step), (0, 0), "the step completes by the scan");
    // Two beats read the 545 cells; the step completes, and the starter is credited.
    let t = beats(&mut w, 20, 1);
    assert_eq!(row(&w).stage, 0, "half a pass");
    beats(&mut w, t, 1);
    let r = row(&w);
    assert_eq!((r.stage, r.step), (1, 0), "the tower's Build step is next");
    assert_eq!(laid_deeds(&w, 0), vec![WorkKey::Seat(1)]);
    assert_eq!(r.stage_starter, None);
    assert!(r.laid.is_empty());
}

#[test]
fn stop_refunds_to_the_starters_bag_and_spills_the_rest() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    for t in 0..2 {
        machine_step(&mut w, &mut ecs, t);
    }
    let (cob, gl) = (locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS));
    assert_eq!(cob, 539, "two ticks of two");
    // The bag holds its two cobblestone and room for two stacks more.
    for i in 0..36 {
        if inv.slot(i).is_none() {
            inv.set_slot(i, Some(ItemStack::new_block(block::DIRT, 64)));
        }
    }
    inv.set_slot(34, None);
    inv.set_slot(35, None);
    let before = held(&inv, block::COBBLESTONE);
    let (anchor, rest) = build::stop(&mut w, STONE, &AuthorKey::Local(1), &keys::local(1, None), &mut inv).expect("the starter stops it");
    assert_eq!(anchor, ANCHOR);
    let back = held(&inv, block::COBBLESTONE) - before;
    let rest_cob: u32 = rest.iter().filter(|s| s.item == Item::Block(block::COBBLESTONE)).map(|s| u32::from(s.count)).sum();
    let rest_gl: u32 = rest.iter().filter(|s| s.item == Item::Block(block::GLASS)).map(|s| u32::from(s.count)).sum();
    assert!(back > 0 && rest_cob > 0, "some fits the bag and the rest does not");
    assert_eq!(back + rest_cob, cob, "every locked cobblestone, in the bag or the rest");
    assert_eq!(held(&inv, block::GLASS) + rest_gl, gl);
    plan::spill_leftovers(&mut ecs, anchor, rest);
    assert_eq!(ground(&ecs, block::COBBLESTONE), rest_cob, "the rest spills at the anchor");
    assert!(!w.construction_anchors.contains_key(&ANCHOR));
    assert_eq!(row(&w).stage_anchor, None);
    assert_eq!(build::stop(&mut w, STONE, &AuthorKey::Local(1), &keys::local(1, None), &mut inv), Err(StopRefusal::LookAgain), "nothing left to stop");
}

#[test]
fn stop_is_refused_to_a_seat_that_is_not_the_starter() {
    // The owner O's world; seat 1 starts the build as itself.
    let (mut w, _) = picked();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, Some(O)).unwrap();
    assert_eq!(row(&w).stage_starter, Some(WorkKey::Seat(1)));
    let chest = (STONE.0 - 2, STONE.1 + 4, STONE.2);
    w.set_block(chest.0, chest.1, chest.2, block::CHEST);
    w.insert_chest(chest, crate::chest::ChestData::new());
    assert!(crate::plan_stop::choices(&w, chest, &AuthorKey::Local(1)).is_empty(), "Auto cannot take a Great Work's lock");
    // Persona B at seat 0 is another person: refused, the build untouched.
    let mut other = Inventory::new();
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(B))), Some(false));
    assert_eq!(build::stop(&mut w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(B)), &mut other), Err(StopRefusal::NotTheStarter));
    assert_eq!(StopRefusal::NotTheStarter.line(), "Only the one who started this build can stop it.");
    assert!(w.construction_anchors.contains_key(&ANCHOR) && row(&w).stage_anchor == Some(ANCHOR));
    assert_eq!(held(&other, block::COBBLESTONE), 0);
    // Seat 0 signed out, the home credit, did not pay: neither its window nor its commit may stop
    // seat 1's build and take the refund (fix round, review major 2: Stop belongs to the paying seat).
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, None)), Some(false), "another seat");
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(1), &keys::local(1, None)), Some(true), "the seat that paid");
    {
        use crate::works::holder::Holder;
        let _g = crate::persona_bound::bound_as(1, None);
        let mut seat0 = Inventory::new();
        let h0 = Holder::open(&w, 0, STONE, 1, 0);
        assert_eq!(build::commit_stop_local(&mut w, 0, &h0, &mut seat0), Err(StopRefusal::NotTheStarter), "seat 0 takes nothing");
        assert_eq!(held(&seat0, block::COBBLESTONE) + held(&seat0, block::GLASS), 0);
        assert!(w.construction_anchors.contains_key(&ANCHOR), "the build goes on");
        let h1 = Holder::open(&w, 1, STONE, 2, 0);
        let mut seat1 = Inventory::new();
        assert!(build::commit_stop_local(&mut w, 1, &h1, &mut seat1).is_ok(), "the seat that paid stops it");
        assert!(held(&seat1, block::COBBLESTONE) > 0, "and the refund is its own");
    }
    // A persona-started build: seat 1 (another person) may not stop it.
    let (mut w, _) = picked();
    start_as(&mut w, &actor(0, Some(B)), &mut bag(545, 2), Some(O)).unwrap();
    assert_eq!(row(&w).stage_starter, Some(person(B)));
    assert_eq!(build::stop(&mut w, STONE, &AuthorKey::Local(1), &keys::local(1, None), &mut Inventory::new()), Err(StopRefusal::NotTheStarter));
    // Another person later at the seat that paid is not the payer either.
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(C))), Some(false));
    assert_eq!(build::stop(&mut w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(C)), &mut Inventory::new()), Err(StopRefusal::NotTheStarter));
    assert!(build::stop(&mut w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(B)), &mut Inventory::new()).is_ok(), "B may");
}

#[test]
fn breaking_the_stone_in_stage_one_cancels_the_build_and_spills_the_lock_at_the_anchor() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    machine_step(&mut w, &mut ecs, 0);
    let (cob, gl) = (locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS));
    assert!(pick::break_refusal(&w, STONE).is_none(), "the first stage may be abandoned");
    let bag_before = (held(&inv, block::COBBLESTONE), held(&inv, block::GLASS));
    // Broken by any path (the funnel).
    w.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert!(w.works.is_empty(), "the Work goes");
    assert!(!w.construction_anchors.contains_key(&ANCHOR), "and its stage build");
    assert!(w.authors.starter(ANCHOR).is_none());
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), bag_before, "nothing goes into anyone's bag");
    // The next machine sweep spills the whole lock at the anchor, on every path.
    machine_step(&mut w, &mut ecs, 1);
    assert_eq!((ground(&ecs, block::COBBLESTONE), ground(&ecs, block::GLASS)), (cob, gl));
    assert!(w.works.spills().is_empty(), "spilled once, gone from the field");
    let near = ecs.query::<(&crate::entity::ItemEntity, &crate::entity::Position)>().iter().all(|(_, (_, p))| (p.0.x - ANCHOR.0 as f32).abs() < 2.0 && (p.0.z - ANCHOR.2 as f32).abs() < 2.0);
    assert!(near, "at the anchor");
}

#[test]
fn a_save_mid_stage_build_resumes_and_still_plants_no_plaque() {
    let _g = WorldsRootGuard::new("works-build-reopen");
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    for t in 0..10 {
        machine_step(&mut w, &mut ecs, t);
    }
    let (placed, cob) = (w.construction_anchors[&ANCHOR].placed_index, locked(&w, ANCHOR, block::COBBLESTONE));
    assert_eq!(placed, 20);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("reopen", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    // The real opener: the Work, its anchor and its lock come back as they were.
    let mut back = World::new();
    save::load_world("reopen", &mut back).unwrap();
    back.pace = 2;
    let r = row(&back);
    assert_eq!(r.stage_anchor, Some(ANCHOR));
    assert_eq!(r.stage_starter, Some(WorkKey::Seat(1)));
    assert_eq!(back.construction_anchors[&ANCHOR].placed_index, placed);
    assert_eq!(locked(&back, ANCHOR, block::COBBLESTONE), cob, "the lock as saved");
    assert!(build::is_work_anchor(&back, ANCHOR));
    assert!(!back.works_cells.is_empty(), "the Build cells are watched again");
    // The same sweep resumes it, and it still ends with no plaque.
    let mut ecs = hecs::World::new();
    run_build(&mut back, &mut ecs, ANCHOR, 400);
    assert_eq!(count_in(&back, (-4, BASE - 1, -4), (20, BASE + 40, 20), block::ARCHITECT_PLAQUE), 0, "no plaque");
    assert!(back.architect_plaques.is_empty());
    assert_eq!(back.plan_builds.counts(&crate::plan_builds::build_key(&def::stage_plan("lighthouse_footing").unwrap())).built, 0);
    beats(&mut back, 20, 2);
    assert_eq!((row(&back).stage, row(&back).step), (1, 0), "the step completes");
}

#[test]
fn the_starter_is_credited_although_complete_build_clears_the_author_starter() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    start_as(&mut w, &actor(0, Some(B)), &mut bag(545, 2), Some(O)).unwrap();
    assert_eq!(row(&w).stage_starter, Some(person(B)));
    run_build(&mut w, &mut ecs, ANCHOR, 400);
    assert!(w.authors.starter(ANCHOR).is_none(), "complete_build's end clears the anchor's starter");
    assert_eq!(row(&w).stage_starter, Some(person(B)), "field 69 keeps it");
    beats(&mut w, 20, 2);
    assert_eq!(laid_deeds(&w, 0), vec![person(B)], "B laid nothing by hand and is credited as the starter");
}

#[test]
fn restore_cancels_and_spills_the_anchor_of_a_dropped_work() {
    let (mut w, _) = picked();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    let (cob, gl) = (locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS));
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    let s = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    // Restored with no chunk: the stone is not there, so the Work is dropped and its anchor cancelled and queued.
    let mut back = World::new();
    save::apply_world_save_state(&mut back, &s);
    assert!(back.works.is_empty(), "the Work is dropped");
    assert!(!back.construction_anchors.contains_key(&ANCHOR), "its anchor is cancelled");
    let mut ecs = hecs::World::new();
    machine_step(&mut back, &mut ecs, 0);
    assert_eq!((ground(&ecs, block::COBBLESTONE), ground(&ecs, block::GLASS)), (cob, gl), "its lock spills at the anchor");
    // A Work whose stage anchor has no construction anchor any more: its `stage_anchor` becomes None.
    w.construction_anchors.clear();
    let s2 = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    back.set_block(STONE.0, STONE.1, STONE.2, block::WORK_STONE);
    save::apply_world_save_state(&mut back, &s2);
    let r = back.works.get(0).expect("the Work stands").clone();
    assert_eq!(r.stage_anchor, None, "no anchor to point at");
    assert_eq!(r.stage_starter, Some(WorkKey::Seat(1)), "the starter stays for the step");
}

// ── What a settled cell costs ───────────────────────────────────────────────────────────────

#[test]
fn a_work_quote_excludes_cells_already_laid_by_hand() {
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    for (c, b) in cells.iter().take(10) {
        w.set_block(c.0, c.1, c.2, *b);
        w.set_placed(c.0, c.1, c.2, true);
    }
    // A cell holding the wrong block is no settled cell.
    let (g, _) = cells[20];
    w.set_block(g.0, g.1, g.2, block::GLASS);
    let footing = def::stage_plan("lighthouse_footing").unwrap();
    let work = crate::places::paid_cells_for(&w, &footing, ANCHOR, 0, PlacementRule::Work);
    let flat = crate::places::paid_cells_for(&w, &footing, ANCHOR, 0, PlacementRule::Flat);
    assert_eq!(work.get(&block::COBBLESTONE), Some(&533), "ten laid cost nothing");
    assert_eq!(flat.get(&block::COBBLESTONE), Some(&543), "an ordinary build pays for every cell");
    assert_eq!(crate::places::paid_cells(&w, &footing, ANCHOR, 0), flat, "the old entry is the flat rule");
    assert_eq!(build::stage_quote(&w, STONE), Some(vec![(block::COBBLESTONE, 533), (block::GLASS, 2)]));
}

#[test]
fn a_hand_laid_paid_block_after_the_start_costs_the_starter_nothing_and_its_unit_comes_back() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    // A paid cobblestone laid by hand at the last cell the stamp will reach.
    let (c, b) = *footing_cells(&w).last().unwrap();
    assert_eq!(b, block::COBBLESTONE);
    w.set_block(c.0, c.1, c.2, b);
    w.set_placed(c.0, c.1, c.2, true);
    assert!(!w.is_free_cell(c.0, c.1, c.2), "a paid block");
    run_build(&mut w, &mut ecs, ANCHOR, 400);
    assert_eq!(ground(&ecs, block::COBBLESTONE), 1, "the unit locked for it comes back with the leftovers");
    assert_eq!(ground(&ecs, block::GLASS), 0);
}

#[test]
fn a_restored_work_anchor_presettles_without_a_debit() {
    let _g = WorldsRootGuard::new("works-build-presettle");
    let (mut w, _) = picked();
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    let cells = footing_cells(&w);
    for (c, b) in cells.iter().rev().take(5) {
        w.set_block(c.0, c.1, c.2, *b);
        w.set_placed(c.0, c.1, c.2, true);
    }
    let cob = locked(&w, ANCHOR, block::COBBLESTONE);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("presettle", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("presettle", &mut back).unwrap();
    let set = back.presettled.get(&ANCHOR).expect("five cells presettled");
    assert_eq!(set.len(), 5);
    assert!(set.values().all(|p| !p.debited), "none debited");
    assert_eq!(locked(&back, ANCHOR, block::COBBLESTONE), cob, "the lock untouched");
}

#[test]
fn an_ordinary_plan_build_still_debits_a_settled_paid_cell() {
    let reg = BlockRegistry::new();
    let mut w = World::new();
    for x in 0..3 {
        for z in 0..3 {
            w.set_block(x, 59, z, block::STONE);
            w.set_block(x, 60, z, block::STONE);
        }
    }
    let plan = plan::PlanData::debug_3x3_stone();
    let n = plan.cells.len() as u32;
    let mut inv = Inventory::new();
    inv.add_item(ItemStack::new_block(block::STONE, 64));
    plan::start_build(&mut w, &reg, "survival", plan.clone(), 0, (0, 60, 0), &mut inv, &[(100, 100, 100)]).unwrap();
    assert!(!build::is_work_anchor(&w, (0, 60, 0)));
    let last = plan::order_cells_for_build(&plan.cells).last().copied().unwrap();
    let c = plan::stamp_destination((0, 60, 0), &last);
    w.set_block(c.0, c.1, c.2, last.block_id);
    w.set_placed(c.0, c.1, c.2, true);
    // The restore's presettle debits it.
    plan::presettle_on_restore(&mut w);
    assert!(w.presettled[&(0, 60, 0)].values().all(|p| p.debited), "an ordinary build debits a settled paid cell");
    plan::unpresettle(&mut w);
    // And the live stamp consumes its unit: nothing left over.
    while !plan::build_is_complete(&w, (0, 60, 0)) {
        plan::tick_build_reporting(&mut w, (0, 60, 0));
    }
    let done = plan::complete_build(&mut w, (0, 60, 0)).unwrap();
    assert!(done.leftovers.is_empty(), "{n} units for {n} cells");
    assert!(done.plaque.is_some(), "an ordinary build plants its plaque");
}

// ── The Build step scan ─────────────────────────────────────────────────────────────────────

#[test]
fn a_stage_built_by_hand_completes_when_every_cell_matches() {
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    let (missing, _) = cells[300];
    lay_all(&mut w, &[missing]);
    let t = beats(&mut w, 20, 4);
    assert_eq!(row(&w).stage, 0, "one cell short: never");
    let (c, b) = cells[300];
    w.set_block(c.0, c.1, c.2, block::STONE);
    let t = beats(&mut w, t, 4);
    assert_eq!(row(&w).stage, 0, "a wrong block: never");
    w.set_block(c.0, c.1, c.2, b);
    let t = beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 0, "the first beat reads only part of the pass");
    beats(&mut w, t, 1);
    let r = row(&w);
    assert_eq!((r.stage, r.step), (1, 0), "every cell matches: the step completes");
    assert!(laid_deeds(&w, 0).is_empty(), "nobody laid 32 through the game and nobody started a build");
    assert!(w.works_cells.epoch(crate::works::holder::WorkRef { place: PLACE, incarnation: r.incarnation, id: r.id }).is_some(), "the tower is watched now");
}

/// A stage build under way is the crew's: a pass waits for it to end, even when every cell already stands.
#[test]
fn the_scan_waits_for_a_live_stage_build() {
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 4);
    assert_eq!(row(&w).stage, 0, "no completion while its anchor stands");
    run_build(&mut w, &mut ecs, ANCHOR, 400);
    assert_eq!(ground(&ecs, block::COBBLESTONE), 543, "every cell was laid by hand: the whole lock comes back");
    beats(&mut w, t, 2);
    assert_eq!(row(&w).stage, 1, "then it completes");
    assert_eq!(laid_deeds(&w, 0), vec![WorkKey::Seat(1)], "the starter");
}

#[test]
fn a_socket_lamp_or_plaque_cell_is_not_a_build_cell() {
    let def = lighthouse();
    let mut w = site_world();
    let mut r = testing::chosen(PLACE, STONE);
    let at = |c: [i16; 3]| (STONE.0 + i32::from(c[0]), STONE.1 + i32::from(c[1]), STONE.2 + i32::from(c[2]));
    let mut never: Vec<Cell> = vec![at(def.lamp), at(def.plaque)];
    if let Some(def::StepDef::Keystones { sockets, .. }) = def.stages[1].steps.get(1) {
        never.extend(sockets.iter().map(|s| at(*s)));
    }
    assert_eq!(never.len(), 6);
    for (stage, plan_name) in [(0u8, "lighthouse_footing"), (1, "lighthouse_tower"), (3, "lighthouse_lamp")] {
        r.stage = stage;
        let (_, _, cells) = build::build_cells(def, &r).expect("a Build step");
        assert_eq!(cells.len(), def::stage_plan(plan_name).unwrap().cells.len(), "{plan_name}: every Plan cell");
        assert!(cells.iter().all(|(c, _)| !never.contains(c)), "{plan_name}: no socket, lamp or plaque cell");
    }
    // The tower completes while its sockets hold anything (here, air).
    r.stage = 1;
    w.works.pick(r).unwrap();
    build::reindex(&mut w);
    lay_all(&mut w, &[]);
    let sockets: Vec<Cell> = never[2..].to_vec();
    assert!(sockets.iter().all(|c| w.get_block(c.0, c.1, c.2) == block::AIR));
    beats(&mut w, 20, 3);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "the Keystones step is next");
}

#[test]
fn a_real_edit_behind_the_cursor_before_the_last_beat_stops_completion() {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 1);
    assert_eq!(w.works_cells.last_reads(), SCAN_BUDGET, "half the pass");
    // An edit behind the cursor: the first cell taken out and put back. It stands as designed again, but the
    // pass that read it is no longer evidence.
    let (c, b) = footing_cells(&w)[0];
    w.set_block(c.0, c.1, c.2, block::AIR);
    w.set_block(c.0, c.1, c.2, b);
    let t = beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 0, "the pass ends at a later epoch: no completion");
    let t = beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 0, "a new pass, half read");
    beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 1, "and then it completes");
}

#[test]
fn a_piston_push_into_a_checked_cell_restarts_the_pass() {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    // The footing's west wall at z = 8: x = 2 and 3 are wall, x = 4 is the hall. A cobblestone at x = 1 and a
    // piston at x = 0 facing east push the wall one in: every Build cell still holds cobblestone.
    let wall = (2, BASE, 8);
    assert!(footing_cells(&w).iter().any(|(c, _)| *c == wall), "a Build cell, read in the first beat");
    w.set_block(1, BASE, 8, block::COBBLESTONE);
    let meta = (0..6u8).find(|m| crate::piston::facing_delta(*m) == (1, 0, 0)).expect("east");
    let t = beats(&mut w, 20, 1);
    let changed = crate::piston::extend(&mut w, (0, BASE, 8), meta);
    assert!(changed.contains(&wall), "the push wrote the checked cell");
    assert_eq!(w.get_block(wall.0, wall.1, wall.2), block::COBBLESTONE, "which still settles");
    let t = beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 0, "the pass restarts");
    beats(&mut w, t, 2);
    assert_eq!(row(&w).stage, 1, "a clean pass completes");
}

#[test]
fn an_evicted_volume_chunk_pauses_completion() {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 1);
    assert!(w.evict_column(0, 0), "the column is kept in the evicted store");
    // Block reads see through the store, so every cell still settles; but the volume is not loaded.
    let t = beats(&mut w, t, 4);
    assert_eq!(row(&w).stage, 0, "no completion while a volume chunk is out");
    assert!(w.restore_column(0, 0));
    let t = beats(&mut w, t, 1);
    assert_eq!(row(&w).stage, 0, "its return starts the pass again");
    beats(&mut w, t, 2);
    assert_eq!(row(&w).stage, 1);
    // A chunk replaced under a pass (a load, a received chunk: no `set_block`) with a checked cell gone.
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 1);
    let (c, _) = footing_cells(&w)[0];
    let (cx, cy, cz) = World::block_to_chunk(c.0, c.1, c.2);
    let old = w.get_chunk(cx, cy, cz).unwrap();
    let mut chunk = crate::chunk::Chunk::new();
    for (x, y, z) in (0..16).flat_map(|x| (0..16).flat_map(move |y| (0..16).map(move |z| (x, y, z)))) {
        chunk.set(x, y, z, old.get(x, y, z));
    }
    chunk.set(c.0.rem_euclid(16) as usize, c.1.rem_euclid(16) as usize, c.2.rem_euclid(16) as usize, block::AIR);
    w.insert_chunk(cx, cy, cz, chunk);
    beats(&mut w, t, 4);
    assert_eq!(row(&w).stage, 0, "the pass that read the old chunk is no evidence");
}

#[test]
fn the_scan_reads_at_most_512_cells_a_beat_world_wide() {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    // A second Work, in another Place, every cell laid.
    let far = (8 + 16 * 12, BASE, 8);
    let place2 = PlaceKey::new(12, 0);
    site_at(&mut w, far, place2);
    w.works.pick(crate::works::state::SavedWork::chosen(def::LIGHTHOUSE, place2, 1, far, 0, 0)).unwrap();
    build::reindex(&mut w);
    let anchor2 = build::stage_anchor_at(lighthouse(), 0, far).unwrap();
    let footing = def::stage_plan("lighthouse_footing").unwrap();
    for c in &footing.cells {
        let d = plan::stamp_destination(anchor2, c);
        w.set_block(d.0, d.1, d.2, c.block_id);
    }
    let stage2 = |w: &World| w.works.get(w.works.at_stone(far).unwrap()).unwrap().stage;
    let mut t = 20;
    for k in 0..2 {
        t = beats(&mut w, t, 1);
        assert_eq!(w.works_cells.last_reads(), SCAN_BUDGET, "beat {k}: the whole budget, world-wide");
        assert_eq!((row(&w).stage, stage2(&w)), (0, 0), "beat {k}: 1,090 cells take three beats");
    }
    beats(&mut w, t, 1);
    assert_eq!(w.works_cells.last_reads(), 2 * (545 - SCAN_BUDGET), "the 33 left of each pass, from one shared budget");
    assert_eq!((row(&w).stage, stage2(&w)), (1, 1), "both complete in the third");
    // Idle: an empty index reads nothing.
    let mut idle = World::new();
    crate::works::build::scan_beat(&mut idle, 20);
    assert_eq!(idle.works_cells.last_reads(), 0);
}

#[test]
fn the_cell_index_is_rebuilt_after_every_restore_path() {
    let _g = WorldsRootGuard::new("works-build-index");
    let (w, _) = picked();
    assert!(!w.works_cells.is_empty(), "a pick watches its first stage");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    // The folder writer and opener.
    save::save_world("index", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("index", &mut back).unwrap();
    assert!(!back.works_cells.is_empty(), "native load");
    // The autosave.
    save::autosave_world("index-auto", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_autosave("index-auto", &mut back).unwrap();
    assert!(!back.works_cells.is_empty(), "autosave load");
    // The web build's archive and a handover's import (`apply_world_save_state`).
    let s = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    back.set_block(STONE.0, STONE.1, STONE.2, block::WORK_STONE);
    save::apply_world_save_state(&mut back, &s);
    assert!(!back.works_cells.is_empty(), "archive load");
    // A restore whose Work is dropped leaves nothing watched; a world change empties it.
    let mut gone = World::new();
    save::apply_world_save_state(&mut gone, &s);
    assert!(gone.works_cells.is_empty(), "no Work, no index");
    back.clear();
    assert!(back.works_cells.is_empty(), "World::clear");
    // The dedicated server's opener.
    let mut h = super::plan_keep_save::fresh("index-server");
    site_at(&mut h.server.world, STONE, PLACE);
    h.server.world.works.pick(testing::chosen(PLACE, STONE)).unwrap();
    h.server.try_save().unwrap();
    let opened = super::plan_keep_save::reopen("index-server");
    assert!(!opened.server.world.works_cells.is_empty(), "server open");
}

/// The Keep authority restore reconciles (and so reindexes) after it prunes the unbound sections.
#[test]
fn the_keep_restore_rebuilds_the_cell_index() {
    use super::authority_checkpoint::{fixture, restore, settle};
    use super::twin_run::run_to;
    let _root = WorldsRootGuard::new("works-build-keep-index");
    let mut a = fixture("works-build-keep", 0);
    run_to(&mut a, 20);
    let (cx, cz) = *a.server.loaded_columns.iter().min().expect("a column is held");
    let held = (-1..=crate::world::MAX_CHUNK_Y).find(|cy| a.server.world.get_chunk(cx, *cy, cz).is_some_and(|c| !c.is_empty())).expect("a section");
    let standing = (cx * 16 + 2, held * 16 + 2, cz * 16 + 2);
    a.server.world.set_block(standing.0, standing.1, standing.2, block::WORK_STONE);
    a.server.world.works.pick(testing::chosen(PLACE, standing)).unwrap();
    settle(&mut a);
    a.server.persist_authority().expect("persists");
    let bytes = a.server.checkpoint().expect("checkpoints");
    let b = restore(&a, &bytes).expect("restores");
    assert_eq!(b.world.works.len(), 1);
    assert!(!b.world.works_cells.is_empty(), "the Keep restore watches the stage again");
}

// ── Laid ────────────────────────────────────────────────────────────────────────────────────

/// Place `b` at `c` (the arm's write) and count it for `raw` (the arm's call).
fn lay(w: &mut World, c: Cell, b: BlockId, raw: &WorkKey, local: bool) -> bool {
    w.set_block(c.0, c.1, c.2, b);
    w.set_placed(c.0, c.1, c.2, true);
    build::note_laid(w, c, b, raw, local, None)
}

#[test]
fn laid_names_authors_of_32_cells_and_not_31() {
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    let mut it = cells.iter();
    for (c, b) in it.by_ref().take(40) {
        lay(&mut w, *c, *b, &person(B), false);
    }
    for (c, b) in it.by_ref().take(31) {
        lay(&mut w, *c, *b, &person(C), false);
    }
    let r = row(&w);
    let cells_of = |k: &WorkKey| r.laid.iter().find(|(p, _)| p == k).map_or(0, |(_, cs)| cs.len());
    assert_eq!(cells_of(&person(B)), usize::from(LAID_CAP), "B's entry stops at 32 cells");
    assert_eq!(cells_of(&person(C)), 31);
    lay_all(&mut w, &[]);
    beats(&mut w, 20, 2);
    assert_eq!(laid_deeds(&w, 0), vec![person(B)], "32 is Laid; 31 is not");
    assert!(row(&w).laid.is_empty(), "the working figure is cleared");
    // B is a guest of the place: the deed is a hand lent (T §7.2); C has none.
    let place = w.places.places.get(&PLACE).unwrap();
    let lent = |k: [u8; 32]| place.pending.get(&AuthorKey::Npub(npub(k))).is_some_and(|p| p.earned & crate::places::standing::DEED_LENT_A_HAND != 0);
    assert!(lent(B), "B lent a hand");
    assert!(!lent(C), "C did not");
}

#[test]
fn laid_counts_only_cells_that_settle_as_planned() {
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    let glass_cell = cells.iter().find(|(_, b)| *b == block::GLASS).unwrap().0;
    let (cob_cell, _) = cells[0];
    // The wrong block at a Build cell.
    assert!(!lay(&mut w, glass_cell, block::COBBLESTONE, &person(B), false), "cobblestone where glass is planned");
    // A cell in the volume that is no Build cell (the hall).
    assert!(!lay(&mut w, (STONE.0 + 1, STONE.1, STONE.2), block::COBBLESTONE, &person(B), false), "the hall");
    // Outside the volume.
    assert!(!lay(&mut w, (40, BASE, 40), block::COBBLESTONE, &person(B), false), "outside");
    // A cell of a later stage (the tower stands from the stone's layer 8).
    assert!(!lay(&mut w, (2, BASE + 8, 8), block::COBBLESTONE, &person(B), false), "a later stage's cell");
    assert!(row(&w).laid.is_empty());
    // The planned block at a Build cell.
    assert!(lay(&mut w, cob_cell, block::COBBLESTONE, &person(B), false));
    assert!(lay(&mut w, glass_cell, block::GLASS, &person(B), false));
    assert_eq!(row(&w).laid, vec![(person(B), vec![cob_cell, glass_cell])]);
    // A keyless body counts for nobody (the joiner arm passes no key; `Someone` is nobody).
    assert!(!lay(&mut w, cells[1].0, block::COBBLESTONE, &WorkKey::Someone, false));
    assert_eq!(row(&w).laid, vec![(person(B), vec![cob_cell, glass_cell])]);
    // Any later write to a laid cell takes it out of the record: what stands there is no longer B's.
    w.set_block(cob_cell.0, cob_cell.1, cob_cell.2, block::AIR);
    assert_eq!(row(&w).laid, vec![(person(B), vec![glass_cell])]);
    // (The two arms that call it are driven in `the_local_arm_*` and `the_joined_arm_*` below.)
}

#[test]
fn home_and_its_bound_persona_share_one_laid_count() {
    let _g = crate::persona_bound::bound_as(1, None);
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    for (c, b) in cells.iter().take(20) {
        w.set_block(c.0, c.1, c.2, *b);
        assert!(build::note_laid_local(&mut w, 0, *c, *b, || None), "seat 0 signed out is the home credit");
    }
    let firsts: Vec<Cell> = cells.iter().take(20).map(|(c, _)| *c).collect();
    assert_eq!(row(&w).laid, vec![(WorkKey::Home, firsts.clone())]);
    // A signs in at seat 0 (proven) on this unowned world and lays: the home credit binds to A, one tally.
    crate::persona_bound::rebind(2, Some(A));
    for (c, b) in cells.iter().skip(20).take(12) {
        w.set_block(c.0, c.1, c.2, *b);
        assert!(build::note_laid_local(&mut w, 0, *c, *b, || None));
    }
    assert_eq!(row(&w).home_as, Some(person(A)));
    let all32: Vec<Cell> = cells.iter().take(32).map(|(c, _)| *c).collect();
    assert_eq!(row(&w).laid, vec![(person(A), all32.clone())], "Home's 20 and A's 12, one entry");
    // Seat 0 signed out again: it counts as A, and the tally stays at its cap. Seat 1 lays for itself.
    crate::persona_bound::rebind(3, None);
    for (seat, (c, b)) in [(0, cells[40]), (1, cells[41])] {
        w.set_block(c.0, c.1, c.2, b);
        assert_eq!(build::note_laid_local(&mut w, seat, c, b, || None), seat == 1);
    }
    assert_eq!(row(&w).laid, vec![(person(A), all32), (WorkKey::Seat(1), vec![cells[41].0])], "A's entry stays at its cap");
    lay_all(&mut w, &[]);
    beats(&mut w, 20, 2);
    assert_eq!(laid_deeds(&w, 0), vec![person(A)], "one person, one deed");
}

// ── `--no-lend` ─────────────────────────────────────────────────────────────────────────────

#[test]
fn a_no_lend_process_never_stamps_a_work_anchor_in_either_copy() {
    let _g = WorldsRootGuard::new("works-build-no-lend");
    let (mut w, _) = picked();
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("nolend", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let (mut fresh, _) = picked();
    // No stage build starts in a `--no-lend` process.
    let _off = crate::hosted_server::NoLendForTest::on();
    assert_eq!(start_as(&mut fresh, &actor(1, None), &mut bag(545, 2), None), Err(StartRefusal::Asleep));
    // Both copies of a two-world host open the saved world asleep; neither stamps the Work's anchor.
    for copy in 0..2 {
        let mut back = World::new();
        back.plan_keep.set_role(crate::plan_keep::KeepRole::Asleep);
        save::load_world("nolend", &mut back).unwrap();
        assert!(back.works.is_empty(), "copy {copy}: nothing in play");
        assert!(back.construction_anchors.contains_key(&ANCHOR), "copy {copy}: the anchor is carried");
        assert!(build::is_work_anchor(&back, ANCHOR), "copy {copy}: and known as a Work's");
        let lock = locked(&back, ANCHOR, block::COBBLESTONE);
        let mut ecs = hecs::World::new();
        for t in 0..20 {
            machine_step(&mut back, &mut ecs, t);
        }
        assert_eq!(back.construction_anchors[&ANCHOR].placed_index, 0, "copy {copy}: not one cell stamped");
        assert_eq!(locked(&back, ANCHOR, block::COBBLESTONE), lock, "copy {copy}: nothing spent");
        assert_eq!(count_in(&back, (2, BASE, 2), (14, BASE + 7, 14), block::COBBLESTONE), 0, "copy {copy}");
    }
    // Out of `--no-lend`, the same world's anchor is stamped.
    drop(_off);
    let mut back = World::new();
    save::load_world("nolend", &mut back).unwrap();
    let mut ecs = hecs::World::new();
    machine_step(&mut back, &mut ecs, 0);
    assert!(back.construction_anchors[&ANCHOR].placed_index > 0, "awake, it builds");
}

// ── Fix round (review of S9-4) ──────────────────────────────────────────────────────────────

/// Blocker — a save between a cancel (the stone broken) and the next machine sweep keeps the whole remainder: the
/// reopened world spills it once at the anchor; the running world spills it once too, never twice, and a save after
/// its sweep holds nothing more to spill.
#[test]
fn a_save_between_a_cancel_and_the_sweep_keeps_the_whole_remainder() {
    let _g = WorldsRootGuard::new("works-build-cancel-save");
    let (mut w, _) = picked();
    let mut ecs = hecs::World::new();
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    machine_step(&mut w, &mut ecs, 0);
    let (cob, gl) = (locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS));
    assert!(cob > 0 && gl > 0);
    w.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert!(!w.construction_anchors.contains_key(&ANCHOR), "the lock left the anchor");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("cancel-save", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    // The reopened world: the remainder arrives at its first sweep, exactly once.
    let mut back = World::new();
    save::load_world("cancel-save", &mut back).unwrap();
    let mut back_ecs = hecs::World::new();
    machine_step(&mut back, &mut back_ecs, 0);
    assert_eq!((ground(&back_ecs, block::COBBLESTONE), ground(&back_ecs, block::GLASS)), (cob, gl), "the whole remainder, after a reopen");
    machine_step(&mut back, &mut back_ecs, 1);
    assert_eq!((ground(&back_ecs, block::COBBLESTONE), ground(&back_ecs, block::GLASS)), (cob, gl), "once");
    // The running world: once, and a save after its sweep spills nothing on reopening.
    machine_step(&mut w, &mut ecs, 1);
    machine_step(&mut w, &mut ecs, 2);
    assert_eq!((ground(&ecs, block::COBBLESTONE), ground(&ecs, block::GLASS)), (cob, gl), "the running world, once");
    // Once spilled, the lock is ordinary dropped items in the live world: item entities at the anchor, the same
    // as any dropped item (fix round 2, recheck blocker).
    let at_anchor = ecs
        .query::<(&crate::entity::ItemEntity, &crate::entity::Position)>()
        .iter()
        .all(|(_, (_, p))| (p.0 - glam::Vec3::new(ANCHOR.0 as f32, ANCHOR.1 as f32, ANCHOR.2 as f32)).length() < 4.0);
    assert!(at_anchor, "every spilled stack lies at the anchor");
    assert!(w.works.spills().is_empty(), "and the field holds no waiting lock any more");
    // A save after the sweep: the game saves no item on the ground (`save_world` takes no item world; Spec 02,
    // "an item on the ground is not saved"), so an uncollected spill is lost with the session like any dropped
    // item, and the reopened world spills nothing again.
    save::save_world("cancel-save-after", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut after = World::new();
    save::load_world("cancel-save-after", &mut after).unwrap();
    let mut after_ecs = hecs::World::new();
    machine_step(&mut after, &mut after_ecs, 0);
    assert_eq!(ground(&after_ecs, block::COBBLESTONE) + ground(&after_ecs, block::GLASS), 0, "nothing twice");
    assert_eq!((ground(&ecs, block::COBBLESTONE), ground(&ecs, block::GLASS)), (cob, gl), "the live world still holds them");
}

/// Blocker, the restore half — a restore that drops a Work, saved again before any sweep, still carries the lock.
#[test]
fn a_restore_that_drops_a_work_saved_before_the_sweep_keeps_the_remainder() {
    let (mut w, _) = picked();
    let mut inv = bag(545, 2);
    start_as(&mut w, &actor(1, None), &mut inv, None).unwrap();
    let (cob, gl) = (locked(&w, ANCHOR, block::COBBLESTONE), locked(&w, ANCHOR, block::GLASS));
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    let s = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::apply_world_save_state(&mut back, &s);
    assert!(back.works.is_empty() && !back.construction_anchors.contains_key(&ANCHOR), "dropped and cancelled");
    let s2 = save::try_build_world_save(&back, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut again = World::new();
    save::apply_world_save_state(&mut again, &s2);
    let mut ecs = hecs::World::new();
    machine_step(&mut again, &mut ecs, 0);
    machine_step(&mut again, &mut ecs, 1);
    assert_eq!((ground(&ecs, block::COBBLESTONE), ground(&ecs, block::GLASS)), (cob, gl), "the whole lock, once");
}

/// Major 3 — one cell placed, broken and placed again 32 times is one cell: no "Laid".
#[test]
fn one_cell_laid_again_and_again_is_one_cell() {
    let (mut w, _) = picked();
    let (c, b) = footing_cells(&w)[0];
    for _ in 0..40 {
        lay(&mut w, c, b, &person(B), false);
        w.set_block(c.0, c.1, c.2, block::AIR);
    }
    lay(&mut w, c, b, &person(B), false);
    lay_all(&mut w, &[]);
    beats(&mut w, 20, 2);
    assert_eq!(row(&w).stage, 1, "the step completes");
    assert!(laid_deeds(&w, 0).is_empty(), "one cell, however often it was laid, is not 32");
}

/// Major 3 — a cell counts for whoever laid what stands in it: A's cell broken and laid again by B is B's.
#[test]
fn a_cell_laid_by_a_then_relaid_by_b_counts_for_b() {
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    for (c, b) in cells.iter().take(32) {
        lay(&mut w, *c, *b, &person(A), false);
    }
    let (x, xb) = cells[0];
    w.set_block(x.0, x.1, x.2, block::AIR);
    lay(&mut w, x, xb, &person(B), false);
    for (c, b) in cells.iter().skip(32).take(31) {
        lay(&mut w, *c, *b, &person(B), false);
    }
    lay_all(&mut w, &[]);
    beats(&mut w, 20, 2);
    assert_eq!(laid_deeds(&w, 0), vec![person(B)], "A stands in 31 cells now, B in 32");
}

/// Blocker — the largest spill fits in the room the removed row gave back, and every block id this build knows
/// fits in one spill's kinds; a spill the reader would discard is refused.
#[test]
fn a_waiting_spill_fits_in_the_room_of_the_row_it_replaces() {
    use crate::works::state::{self, SavedSpill, MAX_SPILL_KINDS, ROW_RESERVE, SPILL_RESERVE};
    let worst = SavedSpill { anchor: (i32::MAX, 0, i32::MIN), lock: (0..MAX_SPILL_KINDS as u16).map(|b| (b, u32::MAX)).collect() };
    assert_eq!(state::spill_encoded(&worst), SPILL_RESERVE, "the constant is the encoder's");
    assert!(SPILL_RESERVE < ROW_RESERVE);
    assert!(BlockRegistry::new().len() <= MAX_SPILL_KINDS, "every block kind fits one spill");
    assert!(state::check_spill(&worst).is_err(), "u32::MAX of a kind is past what a stage lock can hold (fix round 2)");
    let out_of_order = SavedSpill { anchor: (0, 70, 0), lock: vec![(5, 1), (4, 1)] };
    assert!(state::check_spill(&out_of_order).is_err());
    let empty_kind = SavedSpill { anchor: (0, 70, 0), lock: vec![(5, 0)] };
    assert!(state::check_spill(&empty_kind).is_err());
    let too_many = SavedSpill { anchor: (0, 70, 0), lock: (0..=MAX_SPILL_KINDS as u16).map(|b| (b, 1)).collect() };
    assert!(state::check_spill(&too_many).is_err(), "past the kinds cap");
    // The queue adds stacks of a kind up, in id order, and is counted in the field like a row.
    let mut t = crate::works::table::Works::default();
    let before = (t.encoded_bytes(), t.committed_bytes());
    assert!(t.queue_spill((1, 70, 1), &[ItemStack::new_block(block::GLASS, 2), ItemStack::new_block(block::COBBLESTONE, 64), ItemStack::new_block(block::COBBLESTONE, 3)]));
    let mut lock = vec![(block::GLASS, 2), (block::COBBLESTONE, 67)];
    lock.sort_unstable();
    assert_eq!(t.spills(), &[SavedSpill { anchor: (1, 70, 1), lock }]);
    let saved = t.to_saved();
    assert_eq!(state::validate(&saved), Ok(()));
    let bytes = state::spill_encoded(&saved.spills[0]);
    assert_eq!((t.encoded_bytes(), t.committed_bytes()), (before.0 + bytes, before.1 + bytes));
    assert_eq!(bincode::serialized_size(&saved).unwrap(), t.encoded_bytes(), "encoded is the field's size");
    t.take_spills();
    assert_eq!((t.encoded_bytes(), t.committed_bytes()), before);
}

/// Minor 4 — the window's line beside a stage build says whether the place's crew raises it; a Town that is not
/// alive grants none.
#[test]
fn the_under_way_line_names_the_crew_only_while_it_builds() {
    assert_eq!(crate::works_ui::under_way_line(true), "The place's builders are raising this stage.");
    assert_eq!(crate::works_ui::under_way_line(false), "This stage is being built.");
    let (mut w, _) = picked();
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    let d = w.construction_anchors[&ANCHOR].clone();
    assert!(!crate::places::crews::boosted(&w, ANCHOR, &d), "no crew in a Town that is not alive");
    let (mut w, _) = picked();
    alive(&mut w);
    start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
    let d = w.construction_anchors[&ANCHOR].clone();
    assert!(crate::places::crews::boosted(&w, ANCHOR, &d), "the crew in a living Town");
}

/// Minor 5 — the local arm's entry (`after_local_placement`, what `game_loop` calls after a seat's placement), with
/// seat 0's persona from a real `Publication`: an offline cached or unproven sign-in is the home credit (it binds
/// nothing and is named nowhere); a proven one is itself and binds the home credit on an unowned world; a joined
/// client records nothing; seat 1 is itself.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_local_arm_credits_a_proven_persona_and_never_an_offline_cached_one() {
    use crate::signet::native_signer::{Binding, Provenance, Publication};
    static P: Publication = Publication::new();
    let k = nostr::Keys::generate();
    let (hex_a, a) = (k.public_key().to_hex(), k.public_key().to_bytes());
    let lay_under = |provenance| {
        P.publish(Binding { owner: hex_a.clone(), session: None, provenance });
        let (mut w, _) = picked();
        let (c, b) = footing_cells(&w)[0];
        w.set_block(c.0, c.1, c.2, b);
        assert!(build::note_laid_local_on(&P, &mut w, 0, c, b, || None), "recorded");
        let r = row(&w);
        (r.home_as, r.laid)
    };
    let (c0, _) = {
        let (w, _) = picked();
        footing_cells(&w)[0]
    };
    for unproven in [Provenance::OfflineCache, Provenance::Open] {
        assert_eq!(lay_under(unproven), (None, vec![(WorkKey::Home, vec![c0])]), "{unproven:?}: the home credit, nobody named");
    }
    let me = WorkKey::Npub(npub(a));
    assert_eq!(lay_under(Provenance::Challenged), (Some(me.clone()), vec![(me, vec![c0])]), "a proven persona");
    // The arm's own entry: a joined client records nothing (its server does); seat 1 is itself.
    let _g = crate::persona_bound::bound_as(1, None);
    let (mut w, _) = picked();
    let (c, b) = footing_cells(&w)[0];
    w.set_block(c.0, c.1, c.2, b);
    assert!(!build::after_local_placement(&mut w, true, 1, c, b, "nowhere"), "joined");
    assert!(row(&w).laid.is_empty());
    assert!(build::after_local_placement(&mut w, false, 1, c, b, "nowhere"), "standalone");
    assert_eq!(row(&w).laid, vec![(WorkKey::Seat(1), vec![c])]);
}

/// Minor 5 — the joined arm, through a real `HostedServer` and a joiner's edit on the wire: a verified joiner's
/// planned block is its own laid cell; a keyless joiner's is placed and counted for nobody.
#[test]
fn the_joined_arm_credits_a_verified_joiner_and_never_a_keyless_one() {
    use super::places_joined::{cell_beside, edit, rig, wire};
    for signed in [true, false] {
        let (_g, mut hs, mut j, slot) = rig(if signed { "works-laid-signed" } else { "works-laid-keyless" }, signed);
        let target = cell_beside(&hs, slot, 2, 0, 0);
        // The footing's west wall cell level with the stone and in its row, put at `target`: the stone is then 6
        // blocks east of it, away from the joiner.
        let probe = testing::chosen(PLACE, (0, 100, 0));
        let cells = build::build_cells(lighthouse(), &probe).unwrap().2;
        let (rel, planned) = cells.iter().filter(|(c, b)| c.1 == 100 && c.2 == 0 && *b == block::COBBLESTONE).min_by_key(|(c, _)| c.0).copied().unwrap();
        let stone = (target.0 - rel.0, target.1, target.2);
        let world = &mut hs.server.world;
        world.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
        world.works.pick(testing::chosen(PlaceKey::new(stone.0.div_euclid(16), stone.2.div_euclid(16)), stone)).unwrap();
        build::reindex(world);
        assert!(build::lays_a_build_cell(world, target, planned), "the target is a Build cell");
        wire(&mut j, &mut hs, edit(target, planned));
        assert_eq!(hs.server.world.get_block(target.0, target.1, target.2), planned, "placed");
        let r = hs.server.world.works.get(0).unwrap().clone();
        if signed {
            let me = WorkKey::Npub(super::places_joined::npub());
            assert_eq!(keys::joiner(hs.server.players[slot].verified_pubkey), Some(me.clone()));
            assert_eq!(r.laid, vec![(me, vec![target])], "the verified joiner's cell");
        } else {
            assert_eq!(hs.server.players[slot].verified_pubkey, None);
            assert!(r.laid.is_empty(), "a keyless joiner counts for nobody");
        }
        assert_eq!(r.home_as, None, "a joiner never binds the home credit");
    }
}

/// Major 3 — the saved form: a cell in two entries is a row the reader discards, and an entry's room is its full
/// 32 cells from the first, so a later cell never asks.
#[test]
fn a_laid_cell_is_in_one_entry_and_an_entry_reserves_its_full_room() {
    use crate::works::state;
    let mut w = testing::chosen(PLACE, STONE);
    w.laid = vec![(person(A), vec![(1, BASE, 1)]), (person(B), vec![(2, BASE, 2)])];
    assert_eq!(state::check_row(&w), Ok(()));
    let one = state::bound(&w);
    w.laid[0].1.extend((0..31).map(|i| (10 + i, BASE, 1)));
    assert_eq!(state::bound(&w), one, "31 more cells: the same reservation");
    assert_eq!(state::check_row(&w), Ok(()));
    w.laid[1].1.push((1, BASE, 1));
    assert!(state::check_row(&w).is_err(), "one cell, two entries");
}

// ── Fix round 2 (recheck of S9-4) ───────────────────────────────────────────────────────────

/// Recheck major — a build a proven persona started is that persona's to Stop: the seat's persona proven now must
/// be it. A signed-out occupant of the same seat is refused even when the home credit is bound to that persona,
/// and a save keeps it so. A build the home credit started keeps the exact-seat rule.
#[test]
fn a_signed_out_occupant_cannot_stop_a_proven_starters_build() {
    let (mut w, _) = picked();
    start_as(&mut w, &actor(0, Some(A)), &mut bag(545, 2), None).unwrap();
    assert_eq!(row(&w).home_as, Some(person(A)), "the unowned world's home credit bound to A at the start");
    assert_eq!(row(&w).stage_starter, Some(person(A)));
    assert!(row(&w).stage_starter_proven);
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, None)), Some(false), "seat 0 signed out is not A");
    assert_eq!(build::stop(&mut w, STONE, &AuthorKey::Local(0), &keys::local(0, None), &mut Inventory::new()), Err(StopRefusal::NotTheStarter));
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, Some(A))), Some(true), "A proven at seat 0");
    // Through a save: the same.
    let _g = WorldsRootGuard::new("works-build-proven-stop");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("proven-stop", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("proven-stop", &mut back).unwrap();
    assert!(row(&back).stage_starter_proven, "the flag is saved");
    assert_eq!(build::may_stop(&back, STONE, &AuthorKey::Local(0), &keys::local(0, None)), Some(false), "after a reopen too");
    assert_eq!(build::may_stop(&back, STONE, &AuthorKey::Local(0), &keys::local(0, Some(A))), Some(true));
    // The home credit (seat 0, signed out) starts on a Work whose home credit is bound to A: the exact-seat rule.
    let (mut w, at) = picked();
    assert!(keys::bind_home(&mut w.works, at, &npub(A)));
    start_as(&mut w, &actor(0, None), &mut bag(545, 2), None).unwrap();
    assert_eq!(row(&w).stage_starter, Some(person(A)), "Home counts as A");
    assert!(!row(&w).stage_starter_proven, "but no persona started it");
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(0), &keys::local(0, None)), Some(true), "the seat that paid, signed out");
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(1), &keys::local(1, None)), Some(false), "another seat");
    let mut seat0 = Inventory::new();
    assert!(build::stop(&mut w, STONE, &AuthorKey::Local(0), &keys::local(0, None), &mut seat0).is_ok());
    assert!(held(&seat0, block::COBBLESTONE) > 0, "the refund is the paying seat's");
}

/// Recheck major — a paid start whose starter cannot be recorded (the authorship key table full) is refused
/// before a block is taken, so no build stands that nobody may Stop.
#[test]
fn a_start_whose_starter_cannot_be_recorded_takes_nothing() {
    let (mut w, _) = picked();
    for i in 0..crate::authorship::MAX_KEYS {
        w.authors.set_starter((i as i32, 0, 0), Some(&AuthorKey::Npub(format!("filler{i}"))));
    }
    w.authors.retain_starters(|_| false);
    let mut inv = bag(545, 2);
    let r = start_as(&mut w, &actor(1, None), &mut inv, None);
    assert_eq!(r.map_err(|e| e.line()), Err("Couldn't build that here."), "refused with the generic line");
    assert_eq!((held(&inv, block::COBBLESTONE), held(&inv, block::GLASS)), (545, 2), "nothing taken");
    assert!(!w.construction_anchors.contains_key(&ANCHOR), "no build");
    assert_eq!(row(&w).stage_anchor, None);
}

/// Recheck major — Laid credit a sleeping (`--no-lend`) world carried byte for byte while someone wrote another
/// block into a credited cell is dropped at the next awake restore: a credit stands only on a cell that still holds
/// the block the stage plan wants there.
#[test]
fn an_awake_restore_drops_laid_credit_for_a_cell_changed_while_asleep() {
    let _g = WorldsRootGuard::new("works-build-laid-asleep");
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    let (cob, _) = *cells.iter().find(|(_, b)| *b == block::COBBLESTONE).unwrap();
    for (c, b) in cells.iter().take(5) {
        assert!(lay(&mut w, *c, *b, &person(B), false));
    }
    let credited: Vec<Cell> = cells.iter().take(5).map(|(c, _)| *c).collect();
    assert!(credited.contains(&cob));
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("laid-asleep", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    // Reopened by a `--no-lend` process: the field is carried, and a credited cell gets another block.
    {
        let _off = crate::hosted_server::NoLendForTest::on();
        let mut asleep = World::new();
        save::load_world("laid-asleep", &mut asleep).unwrap();
        assert!(asleep.works.is_empty(), "nothing in play");
        asleep.set_block(cob.0, cob.1, cob.2, block::DIRT);
        save::save_world("laid-asleep", &asleep, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    }
    let mut back = World::new();
    save::load_world("laid-asleep", &mut back).unwrap();
    assert_eq!(back.get_block(cob.0, cob.1, cob.2), block::DIRT);
    let kept: Vec<Cell> = credited.iter().copied().filter(|c| *c != cob).collect();
    assert_eq!(row(&back).laid, vec![(person(B), kept)], "the changed cell's credit is gone; the rest stand");
}

/// Recheck major — a waiting spill is never more than a stage lock can hold: a kind or a spill past
/// `32 * 32 * 32` (a stage Plan's most cells, so its most locked blocks) and a field with more spills than Works are
/// refused by the reader, so a malformed save cannot make the first sweep spawn millions of stacks.
#[test]
fn a_spill_past_what_a_stage_lock_can_hold_is_refused() {
    use crate::works::state::{self, SavedSpill, SavedWorks};
    const MOST: u32 = 32 * 32 * 32;
    assert_eq!(state::MAX_SPILL_COUNT, MOST);
    assert_eq!(state::MAX_SPILLS, state::MAX_WORKS);
    // Every bundled stage Plan's lock is inside the bound, kind by kind and in all.
    for (name, _) in def::STAGE_PLAN_SOURCES {
        let plan = def::stage_plan(name).unwrap();
        let mut kinds: std::collections::BTreeMap<BlockId, u32> = std::collections::BTreeMap::new();
        for c in &plan.cells {
            *kinds.entry(c.block_id).or_default() += 1;
        }
        assert!(kinds.values().sum::<u32>() <= MOST, "{name}");
    }
    let ok = SavedSpill { anchor: (0, 70, 0), lock: vec![(block::COBBLESTONE, MOST)] };
    assert_eq!(state::check_spill(&ok), Ok(()));
    let one_kind = SavedSpill { anchor: (0, 70, 0), lock: vec![(block::COBBLESTONE, MOST + 1)] };
    assert!(state::check_spill(&one_kind).is_err(), "one kind past the bound");
    let in_all = SavedSpill { anchor: (0, 70, 0), lock: vec![(block::COBBLESTONE, MOST / 2 + 1), (block::GLASS, MOST / 2)] };
    assert!(state::check_spill(&in_all).is_err(), "the spill past the bound in all");
    let huge = SavedWorks { works: Vec::new(), spills: vec![SavedSpill { anchor: (0, 70, 0), lock: vec![(block::COBBLESTONE, 50_000_000)] }] };
    assert!(state::validate(&huge).is_err());
    let many = SavedWorks { works: Vec::new(), spills: (0..=state::MAX_WORKS as i32).map(|i| SavedSpill { anchor: (i, 70, 0), lock: vec![(block::COBBLESTONE, 1)] }).collect() };
    assert!(state::validate(&many).is_err(), "more spills than Works");
    // A save holding it: the field starts empty and the first sweep spills nothing.
    let (w, _) = picked();
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    let mut s = save::try_build_world_save(&w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    s.works = Some(crate::works::state::SavedWorksBlob { rows: bincode::serialize(&huge).unwrap() });
    let mut back = World::new();
    save::apply_world_save_state(&mut back, &s);
    assert!(back.works.spills().is_empty(), "refused whole");
    let mut ecs = hecs::World::new();
    machine_step(&mut back, &mut ecs, 0);
    assert_eq!(ground(&ecs, block::COBBLESTONE), 0);
}

/// Fix round 2, mutation round — the edges of the new checks: a credited cell in a chunk that is not loaded keeps its
/// credit at the restore check; a table queues no spill past `MAX_SPILLS`; a row may not hold the proven flag beside
/// a starter that is no persona; a wash clears the flag with the starter, so the washed field still reads.
#[test]
fn the_fix_round_2_checks_hold_at_their_edges() {
    use crate::works::{save as wsave, state};
    // Unloaded keeps its credit.
    let (mut w, _) = picked();
    let cells = footing_cells(&w);
    let (c, b) = cells[0];
    assert!(lay(&mut w, c, b, &person(B), false));
    w.remove_chunk(c.0.div_euclid(16), c.1.div_euclid(16), c.2.div_euclid(16));
    build::prune_laid(&mut w);
    assert_eq!(row(&w).laid, vec![(person(B), vec![c])], "a cell nobody can read keeps its credit");
    // The queue's count.
    let mut t = crate::works::table::Works::default();
    for i in 0..state::MAX_SPILLS {
        assert!(t.queue_spill((i as i32, 70, 0), &[ItemStack::new_block(block::GLASS, 1)]));
    }
    assert!(!t.queue_spill((-1, 70, 0), &[ItemStack::new_block(block::GLASS, 1)]), "no spill past the cap");
    assert_eq!(state::validate(&t.to_saved()), Ok(()));
    // The proven flag only beside a persona.
    let mut r = testing::chosen(PLACE, STONE);
    r.stage_starter = Some(WorkKey::Home);
    r.stage_starter_proven = true;
    assert!(state::check_row(&r).is_err(), "proven beside the home credit");
    r.stage_starter = Some(person(A));
    assert_eq!(state::check_row(&r), Ok(()));
    // A wash takes the flag with the starter.
    let mut blob = wsave::encode(&testing::field(vec![r]));
    wsave::wash(&mut blob, wsave::Boundary::Export);
    let washed = wsave::decode(blob.as_ref().expect("the Work stays")).expect("the washed field reads");
    assert_eq!((washed.works[0].stage_starter.clone(), washed.works[0].stage_starter_proven), (None, false));
}
