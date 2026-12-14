//! Tier 3 S7 (T §8) — Crews through the REAL local game (GPU): `GameState::choose_auto_build`, the Plan Build
//! panel's crew line (`build_choice_crew_line`, what `draw_build_choice` is handed), the start toast, and the
//! build's beats through the game's own logical ticks, standalone and `--solo-hosted` (the lent authority).
//! The joined refusal is `game_harness_a_joiner_cannot_auto_build` (it also asserts no crew row).
//!
//! The one setup shortcut is the Place's own numbers (`pin`, as `places.rs` does): Life and the rungs are set
//! where a Village needs them and re-set before each tick, rather than earned.
use super::*;
use crate::authorship::AuthorKey;
use crate::block;
use crate::local_routing::LocalRouting;
use crate::places::crews;
use crate::places::state::{Member, PlaceKey, RungState, FULL};
use crate::play_mode::PlayMode;
use crate::plan::{CapturedCell, PlanData};
use glam::Vec3;

type Cell = (i32, i32, i32);

fn unique(tag: &str) -> String {
    format!("crews-{tag}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-")
}

/// A row of `n` stone cells along x, its own self link in its chain (as a capture makes it).
fn design(name: &str, n: u8) -> PlanData {
    design_of(name, n, block::STONE)
}

/// A row of `n` cells of `block` along x (Glass has no material class: never free, every cell paid).
fn design_of(name: &str, n: u8, block_id: block::BlockId) -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = name.into();
    p.cells = (0..n).map(|rx| CapturedCell { rx, ry: 0, rz: 0, block_id, meta: 0 }).collect();
    (p.width, p.depth, p.height) = (n, 1, 1);
    p.derivation_chain = vec![crate::plan::DerivationLink {
        author_npub: String::new(),
        plan_name: name.into(),
        license: crate::plan::PlanLicense::default(),
        captured_at: 0,
        plan_hash: crate::plan::content_hash(&p),
    }];
    p
}

/// A Survival world at pace 2, no mobs, seat 0 on a cleared pad, and a Place founded by seat 0 three blocks
/// off its feet, pinned at Village. Returns the game, seat 0's feet and the Place's key.
fn boot(tag: &str, routing: LocalRouting) -> (HeadlessGame, [i32; 3], PlaceKey) {
    isolate_saves();
    let name = unique(tag);
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    hg.state.particles.set_cap(crate::graphics_settings::ParticleLevel::Full);
    let feet = clear_pad(&mut hg, None);
    let hearth = (feet[0] + 3, feet[1], feet[2] + 3);
    crate::test_integration::places::place_hearth(&mut hg.state.world, hearth, &AuthorKey::Local(0)).expect("a Place");
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    pin(&mut hg, key, 4);
    (hg, feet, key)
}

/// The Place alive with its first `run` rungs plentiful (4: Village).
pub(super) fn pin(hg: &mut HeadlessGame, key: PlaceKey, run: usize) {
    let p = hg.state.world.places.places.get_mut(&key).expect("the Place stands");
    p.life = 800;
    p.life_rem = 0;
    p.life_known = true;
    p.was_alive = true;
    for c in &mut p.columns {
        c.eco = 200;
        c.aim = 200;
    }
    for (i, r) in p.rungs.iter_mut().enumerate() {
        let on = i < run;
        *r = RungState { progress: if on { FULL } else { 0 }, plentiful: on };
    }
}

/// A floor for `plan` at an anchor `dz` blocks south of the pad, air above it.
fn site(hg: &mut HeadlessGame, feet: [i32; 3], plan: &PlanData, dz: i32) -> [i32; 3] {
    let anchor = [feet[0] - 6, feet[1] - 1, feet[2] + dz];
    for x in 0..i32::from(plan.width) {
        hg.state.world.set_block(anchor[0] + x, anchor[1], anchor[2], block::STONE);
        for y in 1..=3 {
            hg.state.world.set_block(anchor[0] + x, anchor[1] + y, anchor[2], block::AIR);
        }
    }
    anchor
}

fn cell(a: [i32; 3]) -> Cell {
    (a[0], a[1], a[2])
}

/// Open the Plan Build panel for `seat` as the ghost's confirm does (its quote kept), then press Auto.
fn press_auto(hg: &mut HeadlessGame, seat: usize, plan: &PlanData, anchor: [i32; 3]) {
    let quote = crate::plan::quote_rows(&crate::places::paid_cells(&hg.state.world, plan, cell(anchor), 0));
    hg.state.players[seat].pending_build_choice = Some((plan.clone(), anchor, 0, quote));
    hg.state.choose_auto_build(seat, plan, anchor, 0);
}

fn cursor(hg: &HeadlessGame, anchor: [i32; 3]) -> Option<usize> {
    hg.state.world.construction_anchors.get(&cell(anchor)).map(|d| d.placed_index)
}

/// The cursor's move on each of `n` logical ticks (the Place re-pinned before each).
fn steps(hg: &mut HeadlessGame, key: PlaceKey, anchor: [i32; 3], len: usize, n: u32) -> Vec<usize> {
    let mut out = Vec::new();
    let mut last = cursor(hg, anchor).expect("a build under way");
    for _ in 0..n {
        pin(hg, key, 4);
        assert!(hg.logical_ticks(1).iter().all(|r| r.faults.is_empty()));
        let now = cursor(hg, anchor).unwrap_or(len);
        out.push(now - last);
        last = now;
    }
    out
}

/// How many times `words` was painted on the last frame (every seat's screen).
fn drawn(hg: &HeadlessGame, words: &str) -> usize {
    super::plaque_window::painted(hg).iter().filter(|(t, _, _)| t == words).count()
}

/// Draw three real frames, the Place re-pinned at `run` rungs before each (an egui panel is laid out unseen
/// on the frame it first appears, so the last frame's paint is the panel as it stands).
fn draw(hg: &mut HeadlessGame, key: PlaceKey, run: usize) {
    for _ in 0..3 {
        pin(hg, key, run);
        hg.ui_frames(1);
    }
}

/// `n` of `block` in seat `seat`'s bag, nothing else.
fn stock(hg: &mut HeadlessGame, seat: usize, block_id: block::BlockId, n: u8) {
    let inv = &mut hg.state.players[seat].inventory;
    *inv = crate::inventory::Inventory::new();
    assert!(inv.add_item(crate::item::ItemStack::new_block(block_id, n)).is_none());
}

fn held(hg: &HeadlessGame, seat: usize, block_id: block::BlockId) -> u32 {
    crate::plan::inventory_block_count(&hg.state.players[seat].inventory, block_id)
}

/// Every beat lands exactly `gap` ticks after the one before, none between: the whole run, not only round
/// the first beat.
fn assert_cadence(steps: &[usize], gap: usize, label: &str) {
    let beats: Vec<usize> = steps.iter().enumerate().filter(|(_, s)| **s > 0).map(|(i, _)| i).collect();
    assert!(beats.len() >= 2, "{label}: {steps:?}");
    for w in beats.windows(2) {
        assert_eq!(w[1] - w[0], gap, "{label}: a beat every {gap} ticks: {steps:?}");
    }
}

/// T1a, T8, T10 through the game: the founder's Auto start in a Village shows the member line, starts with
/// the crew toast and row, stamps exactly four cells on each due beat and none on the ticks between, shows
/// dust and hammer motes on a crew beat (two villagers stand by), and ends with the row gone and the plaque
/// placed. Standalone and the lent authority stamp the same cells on the same ticks.
fn member_build(routing: LocalRouting, tag: &str) -> (Vec<usize>, Vec<block::BlockId>) {
    let (mut hg, feet, key) = boot(tag, routing);
    let plan = design("Crew row", 12);
    let anchor = site(&mut hg, feet, &plan, 8);
    assert_eq!(hg.state.build_choice_crew_line(0, anchor), Some(crews::MEMBER_LINE), "{routing:?}: the panel's line");
    press_auto(&mut hg, 0, &plan, anchor);
    assert!(hg.state.world.places.crews.contains(&cell(anchor)), "{routing:?}: the row");
    assert_eq!(toast_text(&hg).as_deref(), Some("Building «Crew row» with the place's crew…"), "{routing:?}");
    for i in 0..2 {
        crate::entity::spawn_mob(&mut hg.state.ecs, crate::mob::MobType::Villager, Vec3::new(anchor[0] as f32 + 2.0 * i as f32, anchor[1] as f32 + 1.0, anchor[2] as f32 + 3.5));
    }
    let live_before = hg.state.particles.live();
    let mut all = Vec::new();
    let mut shown = false;
    let mut last = cursor(&hg, anchor).expect("under way");
    for _ in 0..40 {
        pin(&mut hg, key, 4);
        assert!(hg.logical_ticks(1).iter().all(|r| r.faults.is_empty()));
        let now = cursor(&hg, anchor).unwrap_or(plan.cells.len());
        let s = now - last;
        last = now;
        if s > 0 && !shown {
            assert!(hg.state.particles.live() >= live_before + 8 + 2, "{routing:?}: dust at the cell and a mote over each villager");
            shown = true;
        }
        all.push(s);
    }
    assert!(cursor(&hg, anchor).is_none(), "{routing:?}: completed");
    assert!(hg.state.world.places.crews.is_empty(), "{routing:?}: completion took the row");
    let first = all.iter().position(|&s| s > 0).unwrap();
    assert_eq!(all.iter().copied().filter(|&s| s > 0).collect::<Vec<_>>(), vec![4, 4, 4], "{routing:?}");
    assert_eq!(all[..first].iter().sum::<usize>(), 0, "{routing:?}");
    assert_cadence(&all, 4, &format!("{routing:?}"));
    let blocks = (0..12).map(|x| hg.state.world.get_block(anchor[0] + x, anchor[1] + 1, anchor[2])).collect();
    (all, blocks)
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_crews_a_members_auto_start_is_raised_four_a_beat_standalone_and_lent() {
    let (solo_steps, solo_blocks) = member_build(LocalRouting::Standalone, "member-solo");
    let (lent_steps, lent_blocks) = member_build(LocalRouting::SoloHosted, "member-lent");
    // Tick for tick from each route's first beat, zero entries included: the same sizes on the same ticks.
    let from_first = |s: &[usize]| {
        let f = s.iter().position(|&d| d > 0).expect("a beat");
        s[f..f + 9].to_vec()
    };
    assert_eq!(from_first(&solo_steps), vec![4, 0, 0, 0, 4, 0, 0, 0, 4]);
    assert_eq!(from_first(&solo_steps), from_first(&lent_steps), "the same beats on the same ticks");
    assert_eq!(solo_blocks, lent_blocks, "the same stamps and plaque");
    assert!(solo_blocks.contains(&block::ARCHITECT_PLAQUE));
}

/// T2 through the game: split-screen, seat 0 the founder and seat 1 a guest, both named "Sam". The panel
/// shows seat 1 the guest line and seat 0 the member line; seat 1's Auto start has no crew (two a beat) and
/// changes no toast; seat 0's has one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_crews_a_guest_seat_with_a_members_name_gets_no_crew() {
    let (mut hg, feet, key) = boot("guest", LocalRouting::Standalone);
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + Vec3::new(2.0, 0.0, 0.0)), 1);
    {
        let p = hg.state.world.places.places.get_mut(&key).unwrap();
        p.members.insert(AuthorKey::Local(0), Member { joined_seq: 0, joined_lived_day: 0, last_name: "Sam".into() });
        assert!(!p.members.contains_key(&AuthorKey::Local(1)));
    }
    hg.state.world.places.roster.set([(AuthorKey::Local(0), "Sam".to_string()), (AuthorKey::Local(1), "Sam".to_string())]);
    let plan = design("Guest row", 8);
    let guest_at = site(&mut hg, feet, &plan, 8);
    assert_eq!(hg.state.build_choice_crew_line(1, guest_at), Some(crews::GUEST_LINE));
    assert_eq!(hg.state.build_choice_crew_line(0, guest_at), Some(crews::MEMBER_LINE));
    // The rendered split-screen panel, each seat's own: what the draw call actually paints for that seat.
    let quote = crate::plan::quote_rows(&crate::places::paid_cells(&hg.state.world, &plan, cell(guest_at), 0));
    let choice = (plan.clone(), guest_at, 0, quote);
    hg.state.players[1].pending_build_choice = Some(choice.clone());
    draw(&mut hg, key, 4);
    assert_eq!((drawn(&hg, crews::GUEST_LINE), drawn(&hg, crews::MEMBER_LINE)), (1, 0), "seat 1's panel: the guest line");
    hg.state.players[1].pending_build_choice = None;
    hg.state.players[0].pending_build_choice = Some(choice.clone());
    draw(&mut hg, key, 4);
    assert_eq!((drawn(&hg, crews::GUEST_LINE), drawn(&hg, crews::MEMBER_LINE)), (0, 1), "seat 0's panel: the member line");
    hg.state.players[1].pending_build_choice = Some(choice);
    draw(&mut hg, key, 4);
    assert_eq!((drawn(&hg, crews::GUEST_LINE), drawn(&hg, crews::MEMBER_LINE)), (1, 1), "both panels open, each its own line");
    hg.state.players[0].pending_build_choice = None;
    hg.state.players[1].pending_build_choice = None;
    hg.state.toast = None;
    press_auto(&mut hg, 1, &plan, guest_at);
    assert!(cursor(&hg, guest_at).is_some(), "the guest's build started");
    assert!(hg.state.world.places.crews.is_empty(), "with no crew");
    assert!(hg.state.toast.is_none(), "seat 1 changes no toast (seat 0 only, as today)");
    let s = steps(&mut hg, key, guest_at, plan.cells.len(), 8);
    assert_eq!(s.iter().copied().filter(|&d| d > 0).collect::<Vec<_>>(), vec![2, 2], "the ordinary pace");
    let member_at = site(&mut hg, feet, &plan, 11);
    press_auto(&mut hg, 0, &plan, member_at);
    assert_eq!(hg.state.world.places.crews.iter().copied().collect::<Vec<_>>(), vec![cell(member_at)]);
}

/// T3 through the game:
/// - a start refused for its placement writes no row and leaves another anchor's row alone;
/// - a member's Auto at a guest's RUNNING anchor (refused: a build is under way there) grants that build no
///   crew, keeps its starter and its lock, takes nothing from the member's bag, and the guest's build goes on
///   at the ordinary pace;
/// - the real panel is open (rendered) while the Place is a Village and shows the member line; the Place drops
///   to Hamlet with the panel still open, and the next frame shows no crew line and the same price line;
///   Auto from that panel starts at the ordinary pace with today's toast.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_crews_the_start_rechecks_and_a_refused_start_touches_no_row() {
    let (mut hg, feet, key) = boot("recheck", LocalRouting::Standalone);
    let plan = design("Recheck row", 8);
    let kept = site(&mut hg, feet, &plan, 11);
    press_auto(&mut hg, 0, &plan, kept);
    assert!(hg.state.world.places.crews.contains(&cell(kept)));
    let blocked = site(&mut hg, feet, &plan, 14);
    hg.state.world.set_block(blocked[0] + 2, blocked[1] + 1, blocked[2], block::STONE);
    press_auto(&mut hg, 0, &plan, blocked);
    assert!(cursor(&hg, blocked).is_none(), "refused");
    assert_eq!(toast_text(&hg).as_deref(), Some("Couldn't build that here."));
    assert_eq!(hg.state.world.places.crews.iter().copied().collect::<Vec<_>>(), vec![cell(kept)], "the other row is untouched");

    // A member's Auto at a guest's running anchor.
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + Vec3::new(2.0, 0.0, 0.0)), 1);
    let glass = design_of("Glass row", 8, block::GLASS);
    let occupied = site(&mut hg, feet, &glass, 17);
    stock(&mut hg, 1, block::GLASS, 8);
    press_auto(&mut hg, 1, &glass, occupied);
    assert_eq!(cursor(&hg, occupied), Some(0), "the guest's build is under way");
    assert!(!hg.state.world.places.crews.contains(&cell(occupied)), "with no crew");
    let lock = hg.state.world.construction_anchors[&cell(occupied)].locked_materials.clone();
    assert_eq!(lock, vec![crate::item::ItemStack::new_block(block::GLASS, 8)], "the guest paid every cell");
    assert_eq!(hg.state.world.authors.starter(cell(occupied)), Some(&AuthorKey::Local(1)));
    stock(&mut hg, 0, block::GLASS, 8);
    assert_eq!(hg.state.build_choice_crew_line(0, occupied), Some(crews::MEMBER_LINE), "the member would have a crew here");
    press_auto(&mut hg, 0, &glass, occupied);
    assert_eq!(toast_text(&hg).as_deref(), Some("Couldn't build that here."), "refused: a build is under way");
    assert!(!hg.state.world.places.crews.contains(&cell(occupied)), "the refused start grants the running build no crew");
    assert_eq!(hg.state.world.authors.starter(cell(occupied)), Some(&AuthorKey::Local(1)), "its starter is still the guest");
    assert_eq!(hg.state.world.construction_anchors[&cell(occupied)].locked_materials, lock, "its lock is untouched");
    assert_eq!(cursor(&hg, occupied), Some(0));
    assert_eq!(held(&hg, 0, block::GLASS), 8, "nothing taken from the member's bag");
    let s = steps(&mut hg, key, occupied, glass.cells.len(), 8);
    assert_eq!(s.iter().copied().filter(|&d| d > 0).collect::<Vec<_>>(), vec![2, 2], "the guest's build at the ordinary pace");

    // The rendered panel across the stage change.
    let at = site(&mut hg, feet, &plan, 8);
    let quote = crate::plan::quote_rows(&crate::places::paid_cells(&hg.state.world, &plan, cell(at), 0));
    let price = crate::plan_ui::ghost_price_line(&quote, &hg.state.registry);
    hg.state.players[0].pending_build_choice = Some((plan.clone(), at, 0, quote.clone()));
    draw(&mut hg, key, 4);
    assert_eq!((drawn(&hg, crews::MEMBER_LINE), drawn(&hg, &price)), (1, 1), "the panel opens eligible, with its price");
    draw(&mut hg, key, 3);
    assert_eq!(
        (drawn(&hg, crews::MEMBER_LINE), drawn(&hg, crews::GUEST_LINE), drawn(&hg, &price)),
        (0, 0, 1),
        "drawn again at Hamlet: no crew line, the same price"
    );
    assert_eq!(hg.state.players[0].pending_build_choice.as_ref().map(|c| c.3.clone()), Some(quote.clone()), "the panel's quote is unchanged");
    assert_eq!(crate::plan::quote_rows(&crate::places::paid_cells(&hg.state.world, &plan, cell(at), 0)), quote, "and so is the price now");
    hg.state.choose_auto_build(0, &plan, at, 0);
    assert!(cursor(&hg, at).is_some(), "it starts");
    assert!(!hg.state.world.places.crews.contains(&cell(at)), "with no crew");
    assert_eq!(toast_text(&hg).as_deref(), Some("Building «Plan»…"), "today's toast (a shared screen shows no Plan name)");
    let mut moved = Vec::new();
    let mut last = cursor(&hg, at).unwrap();
    for _ in 0..8 {
        pin(&mut hg, key, 3);
        hg.ticks(1);
        let now = cursor(&hg, at).unwrap_or(plan.cells.len());
        moved.push(now - last);
        last = now;
    }
    assert_eq!(moved.iter().copied().filter(|&d| d > 0).collect::<Vec<_>>(), vec![2, 2], "the ordinary pace");
}
