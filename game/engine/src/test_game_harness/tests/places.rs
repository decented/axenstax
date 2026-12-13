//! Tier 3 S1 step 6 — the Places and the Hearth through the REAL local game: the arms in
//! `game_loop.rs` and the `GameState` glue that no gate test reaches (they need a `GameState` and
//! a GPU), driven the way a player drives them: a right-click with a Hearth in hand, a held
//! break, a held Use, frames and ticks. Standalone and `--solo-hosted`, where the arm is the same.
//!
//! Seat 0 is the keyboard-and-mouse seat; seat 1 is a controller seat. No controller is plugged
//! in on a build box, so seat 1's triggers are set on the pad's state (`pad_for_test`, a
//! `#[cfg(test)]` accessor): the left trigger is Use and the right trigger is break, and the rest
//! of the path (the intent, the raycast, the arms) is the real one.
//!
//! The one setup shortcut is the Place's own numbers (`pin`): a Place's Life and Food rung take
//! minutes of play to earn, so a test sets them where it needs them and re-sets them before each
//! check, rather than waiting on the step. Nothing else is placed by hand.
//!
//! Already in `test_game_harness.rs` and reused rather than repeated here:
//! `game_harness_the_places_system_runs_standalone` (the standalone Places step, pace 0 and
//! pace 2), `game_harness_a_back_press_closes_the_seats_hearth_window` and
//! `game_harness_a_rebound_inventory_press_closes_the_hearth_and_opens_no_inventory`.
use super::*;
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::{ItemStack, MaterialId};
use crate::local_routing::LocalRouting;
use crate::places::hearth::{TOAST_BELONGS, TOAST_CLAIMED, TOAST_GUEST};
use crate::places::state::{Place, PlaceKey, PlaceKind, RungState, FULL};
use crate::places_phase::is_step_tick;
use crate::play_mode::PlayMode;
use crate::sim_lend::SimSystem;
use glam::Vec3;

fn unique(tag: &str) -> String {
    format!("places-{tag}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-")
}

/// A Survival world with a pace, no worldgen village near and no mobs, seat 0 on a cleared stone
/// pad. Returns the game and seat 0's feet cell.
fn boot(tag: &str, routing: LocalRouting) -> (HeadlessGame, [i32; 3]) {
    isolate_saves();
    let name = unique(tag);
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let feet = clear_pad(&mut hg, None);
    (hg, feet)
}

fn both_routings() -> [LocalRouting; 2] {
    [LocalRouting::Standalone, LocalRouting::SoloHosted]
}

/// A second local seat, two blocks east of seat 0 on its pad, as the controller's A press seats one.
fn add_seat_1(hg: &mut HeadlessGame) {
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + Vec3::new(2.0, 0.0, 0.0)), 1);
    hg.state.players[1].hotbar_slot = 0;
}

fn aim_seat(hg: &mut HeadlessGame, seat: usize, at: Vec3) {
    let d = (at - hg.state.players[seat].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[seat].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

/// Aim `seat` at the top face of the floor under `cell` (a placement there goes into `cell`).
fn aim_floor(hg: &mut HeadlessGame, seat: usize, cell: [i32; 3]) {
    aim_seat(hg, seat, Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 - 0.05, cell[2] as f32 + 0.5));
}

/// Aim `seat` at the middle of the block at `cell`.
fn aim_block(hg: &mut HeadlessGame, seat: usize, cell: [i32; 3]) {
    aim_seat(hg, seat, Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5));
}

/// Seat 1's pad: with seat 1 present and no controller owned by seat 0, it reads slot 0.
fn pad(hg: &mut HeadlessGame) -> &mut crate::gamepad::GamepadState {
    hg.state.gamepad.pad_for_test(0)
}

/// One Use press through the seat's real input: seat 0's right mouse button, seat 1's left trigger.
fn use_press(hg: &mut HeadlessGame, seat: usize) {
    hg.state.players[seat].place_cooldown = 0;
    match seat {
        0 => right_click(hg),
        1 => {
            pad(hg).left_trigger = 1.0;
            hg.frames(1);
            pad(hg).left_trigger = 0.0;
        }
        _ => unreachable!("two seats here"),
    }
}

/// Hold the seat's break button for up to `frames` frames, a tick a frame (the break arm's own
/// clock), stopping early once `done` says so. The seat's aim is set by the caller.
fn hold_break(hg: &mut HeadlessGame, seat: usize, frames: u32, mut done: impl FnMut(&HeadlessGame) -> bool) {
    hg.state.input.cursor_captured = true;
    match seat {
        0 => hg.state.input.left_held = true,
        1 => pad(hg).right_trigger = 1.0,
        _ => unreachable!("two seats here"),
    }
    for _ in 0..frames {
        hg.state.tick_accumulator = crate::TICK_DURATION;
        hg.frames(1);
        if done(hg) {
            break;
        }
    }
    match seat {
        0 => hg.state.input.left_held = false,
        _ => pad(hg).right_trigger = 0.0,
    }
    hg.frames(2);
}

fn toast(hg: &HeadlessGame) -> Option<String> {
    hg.state.toast.as_ref().map(|(text, _)| text.clone())
}

/// Give `seat` a stack in hotbar slot 0 and select it.
fn hold(hg: &mut HeadlessGame, seat: usize, stack: ItemStack) {
    let p = &mut hg.state.players[seat];
    p.inventory.set_slot(0, Some(stack));
    p.hotbar_slot = 0;
}

fn held_count(hg: &HeadlessGame, seat: usize) -> Option<u8> {
    hg.state.players[seat].inventory.hotbar_slot(0).map(|s| s.count)
}

fn hearth_stack(n: u8) -> ItemStack {
    ItemStack::new_block(block::HEARTH, n)
}

fn key_of(cell: [i32; 3]) -> PlaceKey {
    PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16))
}

fn place_of(hg: &HeadlessGame, cell: [i32; 3]) -> Option<&Place> {
    hg.state.world.places.places.get(&key_of(cell))
}

fn block_at(hg: &HeadlessGame, cell: [i32; 3]) -> block::BlockId {
    hg.state.world.get_block(cell[0], cell[1], cell[2])
}

/// `seat` places a Hearth at `cell` with a right-click on the floor under it: the real arm judges,
/// takes the item, sets the block and founds. The floor is the pad.
fn place_hearth_by_click(hg: &mut HeadlessGame, seat: usize, cell: [i32; 3]) {
    aim_floor(hg, seat, cell);
    use_press(hg, seat);
}

/// Set a Place's own numbers where a test needs them: alive, Life 800 with every column scanned
/// at that aim (so the step eases to nowhere), and its Food rung Plentiful or not.
fn pin(hg: &mut HeadlessGame, key: PlaceKey, food: bool) {
    let p = hg.state.world.places.places.get_mut(&key).expect("the Place stands");
    p.life = 800;
    p.life_rem = 0;
    p.life_known = true;
    p.was_alive = true;
    for c in &mut p.columns {
        c.eco = 200;
        c.aim = 200;
    }
    p.rungs[0] = RungState { progress: if food { FULL } else { 0 }, plentiful: food };
}

/// Stand `seat` on a fresh stone pad whose feet cell is `feet` (the pad is made, in the world and
/// so in a lent server's, the way `clear_pad` makes the first one).
fn stand_on_pad(hg: &mut HeadlessGame, seat: usize, feet: [i32; 3]) {
    for x in feet[0] - 3..=feet[0] + 3 {
        for z in feet[2] - 4..=feet[2] + 3 {
            hg.state.world.set_block(x, feet[1] - 1, z, block::STONE);
            for y in feet[1]..feet[1] + 4 {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    put(hg, seat, feet);
}

/// Move `seat` to the feet cell `feet` (a pad already stands there).
fn put(hg: &mut HeadlessGame, seat: usize, feet: [i32; 3]) {
    let p = &mut hg.state.players[seat].player;
    p.pos = Vec3::new(feet[0] as f32 + 0.5, feet[1] as f32, feet[2] as f32 + 0.5);
    p.velocity = Vec3::ZERO;
}

/// Run `n` whole ticks in steps of 100, re-pinning the Place between them so a long wait does not
/// let the Place's own step drift it off what the test set.
fn wait(hg: &mut HeadlessGame, key: PlaceKey, food: bool, n: u32) {
    let mut left = n;
    while left > 0 {
        let step = left.min(100);
        pin(hg, key, food);
        hg.logical_ticks(step);
        left -= step;
    }
    pin(hg, key, food);
}

// ─── 1. The Places step, founded by a seat ─────────────────────────────────────────────────

/// A Hearth placed by a seat founds a Place; the Places step then runs on this path and moves it
/// (it scans, then eases Life); and Creative turns the system's flag on and Survival off again on
/// the very next tick, which is not a Places step, with the Place frozen while it is on.
fn places_step(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(3));
    place_hearth_by_click(&mut hg, 0, cell);
    assert_eq!(block_at(&hg, cell), block::HEARTH, "the click placed the Hearth");
    assert_eq!(held_count(&hg, 0), Some(2), "and took one");
    let key = key_of(cell);
    let p = place_of(&hg, cell).expect("a Place was founded");
    assert_eq!((p.kind, p.hearth, p.founder.clone()), (PlaceKind::Hearth, Some((cell[0], cell[1], cell[2])), Some(AuthorKey::Local(0))));
    assert!(p.members.contains_key(&AuthorKey::Local(0)), "its founder is its first member");
    assert_eq!(hg.state.world.places.places.len(), 1);

    // The step runs on this path: three beats in 60 ticks, and the Place is scanned (3 columns a beat).
    let (tally, cursor) = (hg.state.world.sim_tally.get(SimSystem::Places), place_of(&hg, cell).unwrap().cursor);
    hg.logical_ticks(60);
    assert_eq!(hg.state.world.sim_tally.get(SimSystem::Places) - tally, 3, "three beats in 60 ticks");
    let scanned = place_of(&hg, cell).unwrap().cursor;
    assert_eq!(scanned.wrapping_sub(cursor), 9, "and the Place's scan moved nine columns on");
    assert!(hg.state.world.places.lived_ticks > 0, "a seat is present: lived ticks count");

    // The step moves Life: a Place whose Life is off its aim eases toward it.
    {
        let p = hg.state.world.places.places.get_mut(&key).unwrap();
        p.life_known = true;
        p.life = 0;
        p.life_rem = 0;
        for c in &mut p.columns {
            c.eco = 200;
            c.aim = 250;
        }
    }
    hg.logical_ticks(200);
    let eased = place_of(&hg, cell).unwrap().life;
    assert!(eased > 0, "ten beats of the step eased Life up from 0 (it is {eased})");

    // Creative: the flag follows on the very next tick, a non-step one, and the Place is frozen.
    while is_step_tick(hg.state.tick_counter) || is_step_tick(hg.state.tick_counter + 1) {
        hg.logical_ticks(1);
    }
    assert!(!hg.state.world.places.creative);
    hg.state.set_play_mode(PlayMode::Creative);
    hg.logical_ticks(1);
    assert!(!is_step_tick(hg.state.tick_counter), "the tick between two steps");
    assert!(hg.state.world.places.creative, "Creative is seen on the tick it starts, not only on a step");
    let frozen = {
        let mut places = hg.state.world.places.clone();
        places.creative = false;
        places
    };
    hg.logical_ticks(60);
    let mut now = hg.state.world.places.clone();
    now.creative = false;
    assert_eq!(now, frozen, "three step ticks in Creative scanned, eased and counted nothing");
    // And back: Survival is seen on the next non-step tick, and the Places step moves the Place again.
    while is_step_tick(hg.state.tick_counter) || is_step_tick(hg.state.tick_counter + 1) {
        hg.logical_ticks(1);
    }
    hg.state.set_play_mode(PlayMode::Survival);
    hg.logical_ticks(1);
    assert!(!is_step_tick(hg.state.tick_counter));
    assert!(!hg.state.world.places.creative, "and Survival on the tick it starts");
    let cursor = place_of(&hg, cell).unwrap().cursor;
    hg.logical_ticks(60);
    assert_ne!(place_of(&hg, cell).unwrap().cursor, cursor, "the step runs again once Creative is over");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_places_step_standalone_and_solo_hosted() {
    places_step(LocalRouting::Standalone, "step-standalone");
    places_step(LocalRouting::SoloHosted, "step-solo");
}

// ─── 2. Fed ───────────────────────────────────────────────────────────────────────────────

/// Is the fed leaf one the HUD drew last frame for seat `seat`?
fn leaf_drawn(hg: &HeadlessGame, seat: usize) -> bool {
    let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new(("fed_leaf", seat)));
    hg.state.renderer.egui.ctx.memory(|m| m.areas().visible_last_frame(&layer))
}

/// Seat 0 eats `bread` hungry and hurt, returning (hunger gained, health gained, bread left).
fn eat_once(hg: &mut HeadlessGame, feet: [i32; 3]) -> (u8, f32, Option<u8>) {
    hold(hg, 0, ItemStack::new_material(MaterialId::Bread, 5));
    let c = &mut hg.state.players[0].combat;
    c.max_hunger = 12;
    c.hunger = 2;
    c.health = 1.0;
    c.hunger_drain_ticks = 0;
    c.regen_ticks = 0;
    hg.state.players[0].eat_cooldown = 0;
    aim_floor(hg, 0, [feet[0] + 2, feet[1], feet[2]]);
    right_click(hg);
    let c = &hg.state.players[0].combat;
    (c.hunger - 2, c.health - 1.0, held_count(hg, 0))
}

/// One tick with the timers set, returning the body after: the metabolism's own clock.
fn metabolise(hg: &mut HeadlessGame, hunger_timer: u32, regen_timer: u32, health: f32) -> (u8, f32) {
    let c = &mut hg.state.players[0].combat;
    c.max_hunger = 20;
    c.hunger = 20;
    c.max_health = 20.0;
    c.health = health;
    c.hunger_drain_ticks = hunger_timer;
    c.regen_ticks = regen_timer;
    hg.logical_ticks(1);
    let c = &hg.state.players[0].combat;
    (c.hunger, c.health)
}

fn fed_seat(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, cell);
    let key = key_of(cell);
    let away = [feet[0] + 130, feet[1], feet[2]];

    // ── Inside a Place with Food Plentiful ─────────────────────────────────────────────
    pin(&mut hg, key, true);
    assert!(hg.state.seat_fed(0), "the seat stands in a fed place");
    hg.frames(2);
    assert!(leaf_drawn(&hg, 0), "the HUD draws the leaf beside the hunger bar");
    // Eating gains ceil(1.5 x): bread is worth 5 and fills 8 and heals 8.
    assert_eq!(eat_once(&mut hg, feet), (8, 8.0, Some(4)), "bread (5) is worth ceil(7.5) = 8 inside");
    // Hunger drains every 1,200 ticks: 599 is not yet, 1,199 is.
    pin(&mut hg, key, true);
    assert_eq!(metabolise(&mut hg, 599, 0, 20.0).0, 20, "no drain at 600 ticks inside");
    pin(&mut hg, key, true);
    assert_eq!(metabolise(&mut hg, 1199, 0, 20.0).0, 19, "a drain at 1,200 ticks inside");
    // Regen runs every 40: 39 is the pulse, and each pulse costs a hunger point.
    pin(&mut hg, key, true);
    assert_eq!(metabolise(&mut hg, 0, 39, 10.0), (19, 11.0), "a heart and a point at 40 ticks inside");

    // ── Outside every Place ────────────────────────────────────────────────────────────
    stand_on_pad(&mut hg, 0, away);
    hg.logical_ticks(2);
    assert!(!hg.state.seat_fed(0), "130 blocks off, no place holds the seat");
    hg.frames(2);
    assert!(!leaf_drawn(&hg, 0), "no leaf outside");
    assert_eq!(eat_once(&mut hg, away), (5, 5.0, Some(4)), "bread is worth 5 outside");
    assert_eq!(metabolise(&mut hg, 599, 0, 20.0).0, 19, "the built drain: at 600 ticks outside");
    assert_eq!(metabolise(&mut hg, 0, 39, 10.0), (20, 10.0), "no heart at 40 ticks outside");
    assert_eq!(metabolise(&mut hg, 0, 79, 10.0), (19, 11.0), "a heart and a point at 80 ticks outside");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_fed_seat_eats_more_and_hungers_slower() {
    for (i, routing) in both_routings().into_iter().enumerate() {
        fed_seat(routing, &format!("fed{i}"));
    }
    edge_toasts();
}

/// The edge toast: "Entering <stage>" fires on crossing a Place's border, at most once a minute,
/// with Satoshi's lines (the first Camp, the first walk out) taking the toast's place the first time.
fn edge_toasts() {
    let (mut hg, feet) = boot("edges", LocalRouting::Standalone);
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, cell);
    let key = key_of(cell);
    let away = [feet[0] + 130, feet[1], feet[2]];
    // A second spot inside the same Place (its footprint is nine chunk columns across), clear of the Hearth.
    let inside = [feet[0] + 30, feet[1], feet[2]];
    stand_on_pad(&mut hg, 0, away);
    stand_on_pad(&mut hg, 0, inside);
    hg.state.place_edges.clear();
    let go = |hg: &mut HeadlessGame, to: [i32; 3], n: u32| -> Option<String> {
        put(hg, 0, to);
        pin(hg, key, true);
        hg.state.toast = None;
        hg.logical_ticks(n);
        toast(hg)
    };
    // Outside: the first look learns where the seat stands and shows nothing.
    assert_eq!(go(&mut hg, away, 20), None);
    // In: the first Camp is Satoshi's line, not the toast.
    assert_eq!(go(&mut hg, inside, 20), Some(format!("Satoshi: {}", crate::satoshi::SATOSHI_FIRST_CAMP)));
    // Out: the first walk out is his line too.
    assert_eq!(go(&mut hg, away, 20), Some(format!("Satoshi: {}", crate::satoshi::SATOSHI_FIRST_WALK_OUT)));
    // In again: his lines are spent, so now the two words.
    assert_eq!(go(&mut hg, inside, 20).as_deref(), Some("Entering Camp"));
    // Out and in within the minute: no toast either way.
    assert_eq!(go(&mut hg, away, 20), None, "inside the minute, leaving shows nothing");
    assert_eq!(go(&mut hg, inside, 20), None, "inside the minute, entering shows nothing");
    // A minute later the crossing speaks again.
    wait(&mut hg, key, true, 1200);
    assert_eq!(go(&mut hg, away, 20).as_deref(), Some("Leaving Camp"));
    wait(&mut hg, key, true, 1200);
    assert_eq!(go(&mut hg, inside, 20).as_deref(), Some("Entering Camp"));
}

// ─── 3. Breaking and placing a Hearth ─────────────────────────────────────────────────────

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_mountain_farm_leads_a_goat_ties_it_and_sleeps() {
    use crate::tether::{Tethered, TetherTarget};

    let (mut hg, [x, y, z]) = boot("mountain-farm", LocalRouting::Standalone);
    let post = [x + 2, y, z - 2];
    let bed = [x - 2, y, z];
    for dx in 0..=1 {
        hg.state.world.set_block(post[0] + dx, y, post[2], block::ACACIA_FENCE_POST);
    }
    hg.state.world.set_block(bed[0], y, bed[2], block::BED);
    let pos = Vec3::new(x as f32 + 0.5, y as f32, z as f32 - 2.0);
    let goat = crate::entity::spawn_mob(&mut hg.state.ecs, crate::mob::MobType::Goat, pos);
    hold(&mut hg, 0, ItemStack::new_material(MaterialId::Lead, 1));
    aim_seat(&mut hg, 0, pos + Vec3::Y * 0.55);
    use_press(&mut hg, 0);
    let anchor = |hg: &HeadlessGame| hg.state.ecs.get::<&Tethered>(goat).ok().map(|t| t.target);
    assert_eq!(anchor(&hg), Some(TetherTarget::Player(0)));
    assert_eq!(held_count(&hg, 0), None);

    // Keep Use down past the cooldown. The newly empty hand cannot detach the Lead.
    hg.state.input.right_held = true;
    for _ in 0..12 {
        hg.state.tick_accumulator = crate::TICK_DURATION;
        hg.frames(1);
    }
    assert_eq!(anchor(&hg), Some(TetherTarget::Player(0)));
    hg.state.input.right_held = false;
    hg.frames(1);
    aim_block(&mut hg, 0, post);
    use_press(&mut hg, 0);
    assert_eq!(anchor(&hg), Some(TetherTarget::Post(post)));
    hg.frames(1);

    hg.state.write_clock(0, 0);
    hg.state.players[0].player.pos = Vec3::new(bed[0] as f32 + 0.5, y as f32, bed[2] as f32 + 2.5);
    aim_block(&mut hg, 0, bed);
    hg.frames(1);
    assert_eq!(hg.state.players[0].target_block, Some(bed), "looking at the bed");
    assert!(crate::item_actions::is_night(&hg.state.world, hg.state.world_time));
    use_press(&mut hg, 0);
    assert_eq!(hg.state.players[0].spawn_pos, crate::item_actions::bed_spawn(bed), "bed use at {:?}: {:?}", hg.state.players[0].target_block, toast(&hg));
    assert_eq!(anchor(&hg), Some(TetherTarget::Post(post)), "still tied after sleeping");
    if let Ok(path) = std::env::var("AXENSTAX_MOUNTAIN_FARM_SHOT") {
        hg.state.write_clock(12_000, 0);
        hg.state.players[0].player.pos = Vec3::new(x as f32 + 1.5, y as f32, z as f32 + 2.4);
        let animal = hg.state.ecs.get::<&crate::entity::Position>(goat).unwrap().0;
        let post_centre = Vec3::new(post[0] as f32 + 0.5, y as f32 + 0.7, post[2] as f32 + 0.5);
        aim_seat(&mut hg, 0, (animal + Vec3::Y * 0.6 + post_centre) * 0.5);
        // The cleared test pad spans four columns and crosses the height of a chunk.
        for px in [x - 4, x + 4] {
            for pz in [z - 4, z + 4] {
                for py in [y - 1, y + 3] {
                    hg.state.rebuild_chunk_at(px, py, pz);
                }
            }
        }
        hg.frames(4);
        hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_second_hearth_at_the_claim_boundary() {
    let (mut hg, feet) = boot("hearth-boundary", LocalRouting::Standalone);
    hg.state.world.pace = 1;
    hold(&mut hg, 0, hearth_stack(2));
    let first = [feet[0], feet[1], feet[2] - 3];
    place_hearth_by_click(&mut hg, 0, first);
    assert_eq!(block_at(&hg, first), block::HEARTH);
    assert_eq!(held_count(&hg, 0), Some(1));

    // Walk-out distance and founding distance differ. At +128 on both axes
    // the Hearths are 181 blocks apart, yet their claims share a corner.
    for (dx, dz) in [(128, 0), (128, 128), (144, 0)] {
        let target = [first[0] + dx, first[1], first[2] + dz];
        stand_on_pad(&mut hg, 0, [target[0], target[1], target[2] + 3]);
        hg.frames(2);
        hg.state.toast = None;
        place_hearth_by_click(&mut hg, 0, target);
        if dx == 128 {
            assert_eq!(toast(&hg).as_deref(), Some(TOAST_CLAIMED), "offset ({dx}, {dz})");
            assert_eq!(block_at(&hg, target), block::AIR);
            assert_eq!(held_count(&hg, 0), Some(1));
            assert!(place_of(&hg, target).is_none());
        } else {
            assert_eq!(block_at(&hg, target), block::HEARTH, "clear land at {target:?}, message {:?}", toast(&hg));
            assert_eq!(place_of(&hg, target).and_then(|p| p.hearth), Some((target[0], target[1], target[2])));
            assert_eq!(held_count(&hg, 0), None);
        }
    }
    assert_eq!(block_at(&hg, first), block::HEARTH);
}

fn hearth_rules(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(8));
    hold(&mut hg, 1, hearth_stack(3));
    place_hearth_by_click(&mut hg, 0, cell);
    assert_eq!(block_at(&hg, cell), block::HEARTH);
    let key = key_of(cell);
    hg.logical_ticks(2);

    // ── Seat 1 is a guest of seat 0's place: its strike is refused with the line, the Hearth stands ──
    hg.state.toast = None;
    aim_block(&mut hg, 1, cell);
    hold_break(&mut hg, 1, 600, |hg| toast(hg).is_some() || block_at(hg, cell) != block::HEARTH);
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_GUEST), "the line that says only its people may");
    assert_eq!(block_at(&hg, cell), block::HEARTH, "the Hearth stands");
    assert!(place_of(&hg, cell).is_some_and(|p| p.kind == PlaceKind::Hearth && p.hearth.is_some()), "and the Place with it");

    // ── A Hamlet's hearth belongs to the place: even its founder is refused ──
    for r in 0..3 {
        let p = hg.state.world.places.places.get_mut(&key).unwrap();
        p.rungs[r] = RungState { progress: FULL, plentiful: true };
    }
    hg.state.toast = None;
    aim_block(&mut hg, 0, cell);
    hold_break(&mut hg, 0, 600, |hg| toast(hg).is_some() || block_at(hg, cell) != block::HEARTH);
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_BELONGS));
    assert_eq!(block_at(&hg, cell), block::HEARTH);

    // ── The founder's identical strike on a Camp is not refused: the control for the two above ──
    for r in 1..3 {
        hg.state.world.places.places.get_mut(&key).unwrap().rungs[r] = RungState::default();
    }
    hg.state.toast = None;
    aim_block(&mut hg, 0, cell);
    hold_break(&mut hg, 0, 600, |hg| block_at(hg, cell) != block::HEARTH);
    assert_eq!(block_at(&hg, cell), block::AIR, "the founder broke it");
    assert_eq!(place_of(&hg, cell).map(|p| p.kind), Some(PlaceKind::Removed), "its Place is removed at once");
    assert_ne!(toast(&hg).as_deref(), Some(TOAST_GUEST));
    // Put it back (a Removed place within its days restores): the same Place stands again.
    hg.state.toast = None;
    place_hearth_by_click(&mut hg, 0, cell);
    assert_eq!(place_of(&hg, cell).map(|p| p.kind), Some(PlaceKind::Hearth), "restored by placing it again");

    // ── A Hearth whose footprint overlaps a Place is refused before the item is taken ──
    let near = [feet[0] + 3, feet[1], feet[2] - 3];
    let count = held_count(&hg, 0);
    hg.state.toast = None;
    place_hearth_by_click(&mut hg, 0, near);
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_CLAIMED), "This land is claimed");
    assert_eq!(block_at(&hg, near), block::AIR, "no block went down");
    assert_eq!(held_count(&hg, 0), count, "and nothing was taken");
    assert_eq!(hg.state.world.places.places.len(), 1, "and no second Place");

    // ── In a world with no pace a Hearth is an ordinary block: placed, taken, founds nothing ──
    hg.state.world.pace = 0;
    hg.state.toast = None;
    place_hearth_by_click(&mut hg, 0, near);
    assert_eq!(block_at(&hg, near), block::HEARTH, "placed as a block");
    assert_eq!(held_count(&hg, 0), count.map(|c| c - 1), "and taken");
    assert_eq!(hg.state.world.places.places.len(), 1, "it founded nothing");
    hg.state.world.pace = 2;
}

/// A Hearth placed in a village that has none becomes the village's hearth, and a second is refused.
fn village_hearth(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    hg.state.world.village_anchors.insert((0, 0), feet);
    hg.logical_ticks(20);
    let vkey = key_of(feet);
    let v = hg.state.world.places.places.get(&vkey).expect("the Places step made the village a Place");
    assert_eq!((v.kind, v.hearth), (PlaceKind::Village, None), "a village with no hearth");
    hold(&mut hg, 0, hearth_stack(3));
    let vcell = [feet[0] + 1, feet[1], feet[2] - 3];
    place_hearth_by_click(&mut hg, 0, vcell);
    let why = format!("toast {:?}, held {:?}, target {:?}", toast(&hg), held_count(&hg, 0), hg.state.players[0].target_block);
    assert_eq!(block_at(&hg, vcell), block::HEARTH, "{why}");
    assert_eq!(held_count(&hg, 0), Some(2), "one taken");
    let v = hg.state.world.places.places.get(&vkey).unwrap();
    assert_eq!((v.kind, v.hearth), (PlaceKind::Village, Some((vcell[0], vcell[1], vcell[2]))), "the village's hearth is the one placed");
    assert_eq!(hg.state.world.places.places.len(), 1, "no new Place was founded for it");
    // A second Hearth in that village: it has one now.
    let again = [feet[0] - 2, feet[1], feet[2] - 3];
    hg.state.toast = None;
    place_hearth_by_click(&mut hg, 0, again);
    assert_eq!(toast(&hg).as_deref(), Some(crate::places::hearth::TOAST_HAS_HEARTH));
    assert_eq!((block_at(&hg, again), held_count(&hg, 0)), (block::AIR, Some(2)), "refused, nothing taken");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seat_cannot_break_anothers_hearth() {
    hearth_rules(LocalRouting::Standalone, "rules-standalone");
    hearth_rules(LocalRouting::SoloHosted, "rules-solo");
    village_hearth(LocalRouting::Standalone, "village-standalone");
    village_hearth(LocalRouting::SoloHosted, "village-solo");
}

// ─── 4. Two seats, one Hearth, two windows ───────────────────────────────────────────────

fn window_rect(hg: &HeadlessGame, seat: usize) -> Option<egui::Rect> {
    hg.state.renderer.egui.ctx.memory(|m| m.area_rect(egui::Id::new(("hearth_window", seat))))
}

fn seat_bounds(hg: &HeadlessGame, seat: usize) -> egui::Rect {
    let ppp = hg.state.renderer.egui.ctx.pixels_per_point();
    crate::hearth_ui::window_placement(&hg.state.screens[seat].viewport, ppp).1
}

fn two_seats_open_the_window(routing: LocalRouting, tag: &str) {
    use crate::keybindings::{Action, Binding, Bindings};
    use std::sync::Arc;
    use winit::event::MouseButton;
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let cell = [feet[0] + 1, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, cell);
    let key = key_of(cell);
    pin(&mut hg, key, true);
    // Seat 1 is a guest of that place and a member of nothing.
    hg.logical_ticks(2);
    assert_eq!(hg.state.screens.len(), 2, "split screen");
    let cell_t = (cell[0], cell[1], cell[2]);

    // ── Chat holds seat 0's input; a dialog holds seat 1's: neither window opens ──
    aim_block(&mut hg, 0, cell);
    aim_block(&mut hg, 1, cell);
    hg.state.chat.open = true;
    use_press(&mut hg, 0);
    hg.state.chat.open = false;
    hg.state.players[1].crafting_ui.open = true;
    use_press(&mut hg, 1);
    assert_eq!(hg.state.players[0].open_hearth, None, "chat is open: no window for seat 0");
    assert_eq!(hg.state.players[1].open_hearth, None, "an inventory is open: no window for seat 1");
    hg.state.players[1].crafting_ui.open = false;
    hg.frames(2);
    // Any other per-seat dialog holds a controller seat's Use too (its cursor always reads as captured).
    hg.state.players[1].open_tip_jar = Some((cell[0], cell[1] + 5, cell[2]));
    use_press(&mut hg, 1);
    assert_eq!(hg.state.players[1].open_hearth, None, "a dialog is open: no window for seat 1");
    hg.state.players[1].open_tip_jar = None;
    hg.frames(2);
    assert_eq!(hg.state.players[0].open_hearth, None);
    assert_eq!(hg.state.players[1].open_hearth, None);

    // ── Seat 0 uses the binding it chose: Use on a side mouse button ──
    let mut bindings = Bindings::defaults();
    bindings.rebind(Action::Use, Binding::Mouse(MouseButton::Forward));
    hg.state.input.set_bindings(Arc::new(bindings));
    let hint = crate::hearth_ui::use_hint(hg.state.input.bindings());
    assert!(hint.contains(&Binding::Mouse(MouseButton::Forward).hint_label()), "the hint names the bound button: {hint}");
    assert!(!hint.contains(&Binding::Mouse(MouseButton::Right).hint_label()), "and not the default: {hint}");
    hg.state.players[0].place_cooldown = 0;
    hg.state.input.cursor_captured = true;
    hg.state.input.mouse_button_pressed(MouseButton::Forward);
    hg.frames(2);
    hg.state.input.mouse_button_released(MouseButton::Forward);
    assert_eq!(hg.state.players[0].open_hearth, Some(cell_t), "seat 0's rebound Use opens its window");
    assert_eq!(hg.state.players[1].open_hearth, None, "and only its");

    // ── Seat 1 uses it with its trigger ──
    use_press(&mut hg, 1);
    assert_eq!(hg.state.players[1].open_hearth, Some(cell_t), "seat 1's Use opens its own");
    hg.frames(3);

    // ── The same body, built with no packet; each window in its own half of the screen ──
    assert!(hg.state.remote_client.is_none(), "no client of a server: nothing to ask");
    if let Some(hs) = hg.state.hosted_server.as_ref() {
        assert!(!hs.has_remote_clients(), "and no one on a server to send to");
    }
    let b0 = hg.state.local_hearth_body(0, cell).expect("seat 0's body");
    let b1 = hg.state.local_hearth_body(1, cell).expect("seat 1's body");
    assert!(b0.you_are_member && !b1.you_are_member, "the founder is of the place, the other seat is not");
    let strip = |mut b: crate::hearth_wire::HearthViewBody| {
        b.you_are_member = false;
        b.may_welcome = false;
        b
    };
    assert_eq!(strip(b0.clone()), strip(b1), "everything else about the body is the same");
    assert_eq!(b0.stage, 1, "a Camp");
    let (r0, r1) = (window_rect(&hg, 0).expect("seat 0's window was drawn"), window_rect(&hg, 1).expect("seat 1's window was drawn"));
    for (seat, r) in [(0, r0), (1, r1)] {
        let bounds = seat_bounds(&hg, seat);
        assert!(bounds.expand(1.0).contains_rect(r), "seat {seat}'s window {r:?} stays inside its viewport {bounds:?}");
    }
    assert_ne!(seat_bounds(&hg, 0), seat_bounds(&hg, 1), "two seats, two viewports");
    assert!(!r0.intersects(r1), "and the two windows do not overlap: {r0:?} {r1:?}");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_two_local_seats_open_the_hearth_window() {
    two_seats_open_the_window(LocalRouting::Standalone, "window-standalone");
    two_seats_open_the_window(LocalRouting::SoloHosted, "window-solo");
}

/// Tier 3 S2 B5a (T §7.3) — seat 0 founds a place, seat 1 is its guest. The window lists seat 1 for
/// both seats; the guest's own press is refused with the one note, the founder's lands at once, the
/// guest is then off the list, and a second press is refused. Standalone lists its own seats; a
/// hosted game asks its server's players.
fn welcome_between_seats(routing: LocalRouting, tag: &str) {
    use crate::authorship::AuthorKey;
    use crate::hearth_wire::GuestToken;
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let cell = [feet[0] + 1, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, cell);
    hg.logical_ticks(3);
    let token = GuestToken::Seat { seat: 1 };
    let body = hg.state.local_hearth_body(0, cell).expect("the founder's window");
    assert_eq!(body.guest_rows().iter().map(|(t, _)| *t).collect::<Vec<_>>(), [token], "seat 1 is the one guest");
    assert!(body.may_welcome, "the founder may welcome");
    let as_guest = hg.state.local_hearth_body(1, cell).expect("the guest's window");
    assert!(!as_guest.may_welcome && as_guest.guests.as_slice().len() == 1, "the guest sees the list and has no button");

    // The founder opens the Hearth window by Use, as a player does, and it is drawn; the button's
    // press (`press_welcome`) is what the window's `HearthUiOutcome::Welcome` calls.
    aim_block(&mut hg, 0, cell);
    use_press(&mut hg, 0);
    hg.frames(2);
    assert_eq!(hg.state.players[0].open_hearth, Some((cell[0], cell[1], cell[2])), "the founder's window is open");
    assert!(window_rect(&hg, 0).is_some(), "and drawn");

    hg.state.press_welcome(1, cell, token);
    assert!(hg.state.players[1].hearth_welcome.refused_at.is_some(), "a guest's press is refused with the note");
    assert!(place_of(&hg, cell).unwrap().pending.is_empty(), "and nothing is written");

    hg.state.press_welcome(0, cell, token);
    assert!(hg.state.players[0].hearth_welcome.refused_at.is_none(), "the founder's press landed");
    let row = &place_of(&hg, cell).unwrap().pending[&AuthorKey::Local(1)];
    assert!(row.welcomed && row.earned == 0, "seat 1 is welcomed, with nothing earned");
    assert!(!place_of(&hg, cell).unwrap().members.contains_key(&AuthorKey::Local(1)), "and not admitted by it");
    assert!(hg.state.local_hearth_body(0, cell).unwrap().guests.as_slice().is_empty(), "the window no longer lists it");
    hg.frames(2);
    assert_eq!(hg.state.players[0].open_hearth, Some((cell[0], cell[1], cell[2])), "the window is still open");

    hg.state.press_welcome(0, cell, token);
    assert!(hg.state.players[0].hearth_welcome.refused_at.is_some(), "a second welcome is refused");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seat_welcomes_another_seat_standalone_and_solo_hosted() {
    welcome_between_seats(LocalRouting::Standalone, "welcome-standalone");
    welcome_between_seats(LocalRouting::SoloHosted, "welcome-solo");
}

// ─── 5. A joiner with no key ─────────────────────────────────────────────────────────────

/// The keyless arm of the placement click, the one a local seat cannot reach (a local seat always
/// has a key): a joined client that signed in with no key, in a world with a turn, on open land,
/// is told to sign in and takes and places nothing. Driven through a real guest join to a real
/// dedicated server (`joined_window_client` carries no auth event).
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_keyless_joiner_is_told_to_sign_in_and_places_nothing() {
    isolate_saves();
    let (mut hg, mut server, _slot) = joined_window_client("places-keyless");
    assert!(hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_keyless()), "a guest join carries no key");
    server.server.world.pace = 2;
    hg.state.world.pace = 2;
    let feet = clear_pad(&mut hg, Some(&mut server));
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(3));
    settle(&mut server, &mut hg);
    hg.state.toast = None;
    aim_floor(&mut hg, 0, cell);
    right_click(&mut hg);
    assert_eq!(toast(&hg).as_deref(), Some(crate::places::hearth::TOAST_SIGN_IN), "the line that says to sign in");
    assert_eq!(block_at(&hg, cell), block::AIR, "nothing was predicted");
    assert_eq!(held_count(&hg, 0), Some(3), "and nothing was taken");
    settle(&mut server, &mut hg);
    assert_eq!(server.server.world.get_block(cell[0], cell[1], cell[2]), block::AIR, "and the server heard of no Hearth");
    assert!(server.server.world.places.places.is_empty());
}

// ─── 6. The other local sites, and leaving the world ─────────────────────────────────────

/// T §7.5, "local edit at the other sites": a tool, a bucket or a block over a Hearth asks
/// `commons_blocks_local_edit`, which refuses when the break rule would, with the break rule's own
/// line (not the Commons line), and lets the founder through on a Camp.
fn hearth_at_the_other_local_sites(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let cell = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, cell);
    assert_eq!(block_at(&hg, cell), block::HEARTH);
    let key = key_of(cell);
    hg.logical_ticks(2);
    assert!(!hg.state.joined() && !hg.state.is_creative, "a local Survival world");

    // A guest of the place: refused, with the break rule's line.
    hg.state.toast = None;
    assert!(hg.state.commons_blocks_local_edit(1, cell), "a guest's tool, bucket or block over a Hearth is refused");
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_GUEST));
    assert_ne!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST));

    // The founder on a Camp: the same call is not refused, and shows nothing.
    hg.state.toast = None;
    assert!(!hg.state.commons_blocks_local_edit(0, cell), "the founder may edit its own Camp's Hearth");
    assert_eq!(toast(&hg), None);

    // A Hamlet's hearth belongs to the place: even its founder is refused.
    for r in 0..3 {
        hg.state.world.places.places.get_mut(&key).unwrap().rungs[r] = RungState { progress: FULL, plentiful: true };
    }
    hg.state.toast = None;
    assert!(hg.state.commons_blocks_local_edit(0, cell), "a Hamlet's Hearth is refused to its founder");
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_BELONGS));

    // Any other cell is not asked about the Hearth rule.
    let elsewhere = [feet[0] + 1, feet[1] - 1, feet[2]];
    hg.state.toast = None;
    assert!(!hg.state.commons_blocks_local_edit(1, elsewhere));
    assert_eq!(toast(&hg), None);
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_hearth_under_a_tool_bucket_or_block_at_the_other_local_sites_is_refused() {
    hearth_at_the_other_local_sites(LocalRouting::Standalone, "other-sites-standalone");
    hearth_at_the_other_local_sites(LocalRouting::SoloHosted, "other-sites-solo");
}

/// T §11.2, "Lifetime": leaving a world ends its Hearth windows, the refused-break note and the
/// edge toasts (and Satoshi's Place lines), for every seat.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_leave_world_clears_the_hearth_window_and_edge_toasts() {
    let (mut hg, feet) = boot("leave", LocalRouting::Standalone);
    add_seat_1(&mut hg);
    let cell = [feet[0], feet[1], feet[2] - 3];
    for seat in 0..2 {
        hg.state.players[seat].open_hearth = Some((cell[0], cell[1], cell[2]));
        hg.state.players[seat].hearth_break_tried = Some((cell, web_time::Instant::now()));
        // A first look: the seat's edge state now holds where it stands.
        let _ = hg.state.place_edges.look(seat, 100, None);
    }
    let quiet = format!("{:?}", crate::places_edge::Edges::default());
    assert_ne!(format!("{:?}", hg.state.place_edges), quiet, "the edge state holds both seats");

    hg.state.leave_world(crate::world_exit::SaveChoice::Discard, crate::world_exit::ExitTo::Lobby);
    // Every clause is checked, so a failure names each one that was left standing.
    let mut left = Vec::new();
    for seat in 0..hg.state.players.len() {
        if hg.state.players[seat].open_hearth.is_some() {
            left.push(format!("seat {seat}'s Hearth window"));
        }
        if hg.state.players[seat].hearth_break_tried.is_some() {
            left.push(format!("seat {seat}'s refused-break note"));
        }
    }
    if format!("{:?}", hg.state.place_edges) != quiet {
        left.push("the edge toasts and Satoshi's Place lines".to_string());
    }
    assert!(left.is_empty(), "leave_world left behind: {left:?}");
}

// ─── 7. The Grown-up panel never holds play ──────────────────────────────────────────────

/// Tier 3 S1 — the real HUD in a short seat with the F3 Grown-up panel on, its rows too tall for
/// the seat (it ends with "More figures than fit here."), the pointer resting over it and the cursor
/// free (the window lost focus: native then releases the cursor, and the pointer's last position
/// stays). The panel never takes the pointer, so the play gate in `GameState::tick`
/// (`gameplay_input_suppressed`, fed by egui's `wants_pointer_input`) is never held by it: not with
/// nothing open, not with the inventory open, not after it closes.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_grownup_panel_never_holds_the_play_gate() {
    use crate::game_loop::gameplay_input_suppressed;
    isolate_saves();
    let name = unique("grownup-pointer");
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    // A short seat (1280 x 200): the rows do not fit in it.
    let mut hg = HeadlessGame::boot_into_world_sized(&name, 1280, 200, LocalRouting::Standalone);
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.show_debug = true;
    hg.state.graphics.grownup_panel = true;
    crate::game_window::HEADLESS_UNFOCUSED.with(|f| f.set(true));
    let ctx = hg.state.renderer.egui.ctx.clone();
    hg.frames(4);
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let all_texts = |hg: &HeadlessGame| {
        let mut out = Vec::new();
        hg.state.renderer.egui.last_shapes.iter().for_each(|s| texts(&s.shape, &mut out));
        out
    };
    let painted = |hg: &HeadlessGame| all_texts(hg).iter().any(|t| t == crate::tally_ui::MORE_LINE);
    assert!(painted(&hg), "the panel is drawn and its rows do not fit the short seat: {:?}", all_texts(&hg));
    // The middle of the heading's text: a place a selectable label would take a click.
    let on_text = {
        let mut found = None;
        fn find(shape: &egui::Shape, found: &mut Option<egui::Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == "The Tally" => *found = Some(t.pos + t.galley.size() / 2.0),
                egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, found)),
                _ => {}
            }
        }
        hg.state.renderer.egui.last_shapes.iter().for_each(|s| find(&s.shape, &mut found));
        found.expect("the Grown-up panel's heading was drawn")
    };
    // The pointer rests over the panel (a pass of its own: egui keeps the last position for the next frame).
    let pass = |events: Vec<egui::Event>| {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 200.0))),
            events,
            ..Default::default()
        });
        let _ = ctx.end_pass();
    };
    pass(vec![egui::Event::PointerMoved(on_text)]);
    let held = |hg: &HeadlessGame| {
        let egui = &hg.state.renderer.egui;
        (egui.wants_pointer_input(), gameplay_input_suppressed(false, egui.wants_keyboard_input(), egui.wants_pointer_input()))
    };

    // ── Nothing open, cursor free, pointer over the panel: play is not held ──
    hg.frames(4);
    assert!(!hg.state.players[0].hud_dialog_open() && !hg.state.input.cursor_captured, "no dialog, a free cursor");
    assert!(painted(&hg), "still drawn");
    assert_eq!(held(&hg), (false, false), "the panel never holds the play gate");

    // ── A press and release over the label text: nothing is picked up, the gate is not held ──
    let button = |pressed| egui::Event::PointerButton { pos: on_text, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    pass(vec![button(true)]);
    assert_eq!(held(&hg), (false, false), "pressed over the label text: the gate is not held");
    hg.frames(2);
    pass(vec![button(false)]);
    hg.frames(2);
    assert_eq!(held(&hg), (false, false), "released over the label text: the gate is not held");
    assert!(!ctx.is_using_pointer(), "and the panel is not using the pointer");

    // ── The inventory open: the panel still takes no pointer (the pointer is clear of the inventory) ──
    hg.state.players[0].crafting_ui.open = true;
    hg.frames(4);
    assert!(hg.state.players[0].hud_dialog_open() && !hg.state.input.cursor_captured);
    assert_eq!(held(&hg), (false, false), "with the inventory open the gate is not held either");

    // ── Closed again: the next frame is the same ──
    hg.state.players[0].crafting_ui.open = false;
    hg.frames(1);
    assert!(!hg.state.input.cursor_captured, "still a free cursor");
    assert_eq!(held(&hg), (false, false), "the gate is not held on the next frame");
    crate::game_window::HEADLESS_UNFOCUSED.with(|f| f.set(false));
}

// ── Tier 3 S2 step B1 — hand lighting through the real arms ────────────────────────────────────

fn flint_stack() -> ItemStack {
    ItemStack::new_tool(crate::crafting::Tool::new(crate::crafting::ToolType::FlintAndSteel, crate::crafting::ToolMaterial::Iron))
}

fn pickaxe_stack() -> ItemStack {
    ItemStack::new_tool(crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron))
}

fn flint_durability(stack: Option<&ItemStack>) -> Option<u16> {
    match stack.map(|s| &s.item) {
        Some(crate::item::Item::Tool(t)) if t.tool_type == crate::crafting::ToolType::FlintAndSteel => Some(t.durability),
        _ => None,
    }
}

fn keg_fuse(hg: &HeadlessGame, cell: [i32; 3]) -> u32 {
    hg.state.world.power_device_at((cell[0], cell[1], cell[2])).map_or(0, |d| d.charge)
}

/// Seat 0 holds a pickaxe in the main hand and `off` in the off-hand, and uses what is at `cell`
/// with the real Use press: the hand rule gives the click to the off-hand, and the lifted arms act.
fn strike_with(hg: &mut HeadlessGame, off: ItemStack, cell: [i32; 3]) {
    let p = &mut hg.state.players[0];
    p.inventory.set_slot(0, Some(pickaxe_stack()));
    p.hotbar_slot = 0;
    p.offhand = Some(off);
    aim_block(hg, 0, cell);
    use_press(hg, 0);
    hg.frames(2);
}

fn lights_by_hand(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    hg.state.world.pace = 0; // no Place: nothing is spared yet
    let keg = [feet[0], feet[1], feet[2] - 3];
    let plank = [feet[0] + 2, feet[1], feet[2] - 3];
    let gate = [feet[0] - 2, feet[1], feet[2] - 3];
    hg.state.world.set_block(keg[0], keg[1], keg[2], block::BLASTING_KEG);
    hg.state.world.set_block(plank[0], plank[1], plank[2], block::OAK_PLANKS);
    hg.state.world.set_block(gate[0], gate[1], gate[2], block::OAK_FENCE_GATE);
    let fresh = flint_durability(Some(&flint_stack())).expect("a flint and steel");

    // ── Flint and steel in the off-hand lights the keg's fuse and wears there ──
    strike_with(&mut hg, flint_stack(), keg);
    assert!(keg_fuse(&hg, keg) > 0, "the keg's fuse burns");
    assert_eq!(flint_durability(hg.state.players[0].offhand.as_ref()), Some(fresh - 1), "worn from the off-hand");
    assert_eq!(hg.state.players[0].inventory.slot(0), Some(&pickaxe_stack()), "the pickaxe is untouched");
    // A burning keg is not struck again, and the steel is not worn for it.
    let worn = hg.state.players[0].offhand.clone().unwrap();
    strike_with(&mut hg, worn, keg);
    assert_eq!(flint_durability(hg.state.players[0].offhand.as_ref()), Some(fresh - 1), "a keg already burning costs nothing");
    // Take the keg away before its fuse runs out, so its blast reaches nothing below.
    hg.state.world.set_block(keg[0], keg[1], keg[2], block::AIR);
    hg.state.world.remove_block_entity((keg[0], keg[1], keg[2]));

    // ── The Firestarter in the off-hand sets the struck plank itself alight and never wears ──
    let firestarter = ItemStack::new_material(MaterialId::MagnesiumFirestarter, 1);
    strike_with(&mut hg, firestarter.clone(), plank);
    assert_eq!(block_at(&hg, plank), block::FIRE, "the struck block itself burns");
    assert!(hg.state.fire.active() >= 1, "and the fire system holds the flame");
    assert_eq!(hg.state.players[0].offhand, Some(firestarter), "the Firestarter is kept whole");

    // ── A wooden fence gate struck with a lighter opens, and nothing burns ──
    strike_with(&mut hg, flint_stack(), gate);
    assert_eq!(block_at(&hg, gate), block::OAK_FENCE_GATE, "the gate does not burn");
    assert!(crate::block_shape::is_open(hg.state.world.meta_at(gate[0], gate[1], gate[2])), "it opens: its own Use");
    assert_eq!(flint_durability(hg.state.players[0].offhand.as_ref()), Some(fresh), "and the steel is not worn");

    // ── Use bound to a side mouse button: the strike follows it ──
    {
        use crate::keybindings::{Action, Binding, Bindings};
        use winit::event::MouseButton;
        let mut bindings = Bindings::defaults();
        bindings.rebind(Action::Use, Binding::Mouse(MouseButton::Forward));
        hg.state.input.set_bindings(std::sync::Arc::new(bindings));
        let plank2 = [feet[0] + 2, feet[1], feet[2] - 1];
        hg.state.world.set_block(plank2[0], plank2[1], plank2[2], block::OAK_PLANKS);
        let p = &mut hg.state.players[0];
        p.offhand = Some(flint_stack());
        aim_block(&mut hg, 0, plank2);
        hg.state.players[0].place_cooldown = 0;
        hg.state.input.cursor_captured = true;
        hg.state.input.mouse_button_pressed(MouseButton::Forward);
        hg.frames(2);
        hg.state.input.mouse_button_released(MouseButton::Forward);
        assert_eq!(block_at(&hg, plank2), block::FIRE, "the rebound Use strikes");
        assert_eq!(flint_durability(hg.state.players[0].offhand.as_ref()), Some(fresh - 1));
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seat_lights_a_keg_and_a_plank_by_hand() {
    lights_by_hand(LocalRouting::Standalone, "strike-standalone");
    lights_by_hand(LocalRouting::SoloHosted, "strike-solo");
}

// ─── 7. The guest rule, through the real break arm (Tier 3 S2 step B3, T §7.5) ───────────

/// A guest seat cannot break a block another seat placed in a place; the founder seat can; a guest
/// still breaks its own block; a tool arm that only transforms a block (a hoe) is not a break; outside
/// a place (no pace) and in Creative nothing changes. The held break is the real arm in `game_loop.rs`,
/// and `commons_blocks_local_edit` is the decision every other local site asks.
fn guest_seat_rule(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hg.logical_ticks(2);
    let theirs = [feet[0], feet[1], feet[2] - 3];
    let mine = [feet[0] + 1, feet[1], feet[2] - 3];
    let natural = [feet[0] + 2, feet[1], feet[2] - 3];
    let w = &mut hg.state.world;
    w.place_player_block_as(theirs[0], theirs[1], theirs[2], block::STONE, Some(&AuthorKey::Local(0)));
    w.place_player_block_as(mine[0], mine[1], mine[2], block::STONE, Some(&AuthorKey::Local(1)));
    w.set_block(natural[0], natural[1], natural[2], block::STONE);

    // Seat 1, a guest of seat 0's place, may not break seat 0's block: the line, and the block stands.
    hg.state.toast = None;
    aim_block(&mut hg, 1, theirs);
    hold_break(&mut hg, 1, 600, |hg| toast(hg).is_some() || block_at(hg, theirs) != block::STONE);
    assert_eq!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST), "the Commons' line: a guest seat and a guest joiner are told the same");
    assert_eq!(block_at(&hg, theirs), block::STONE, "the block stands");
    assert_eq!(hg.state.world.author_at(theirs[0], theirs[1], theirs[2]), Some(&AuthorKey::Local(0)), "with its author");
    // The same decision at the other local sites (a tool, a bucket, a block over it): refused for the
    // guest, not for the founder seat, and a transformation (a hoe, bone meal, salt, a tap) is no break.
    hg.state.toast = None;
    assert!(hg.state.commons_blocks_local_edit(1, theirs), "a guest's tool, bucket or block over it");
    assert!(!hg.state.commons_blocks_local_edit_as(1, theirs, true), "a transformation of it is no break");
    assert!(!hg.state.commons_blocks_local_edit(0, theirs), "the founder seat");

    // A guest's own block, and a natural one, break as ever.
    for cell in [mine, natural] {
        aim_block(&mut hg, 1, cell);
        hold_break(&mut hg, 1, 600, |hg| block_at(hg, cell) != block::STONE);
        assert_eq!(block_at(&hg, cell), block::AIR, "a guest breaks {cell:?}");
    }

    // Review of B3 — a door whose halves have different authors (a member's Plan re-authored one
    // half of the guest's door): breaking either half clears both, so the guest may not break its
    // own half, by the break arm or by the other local sites; both halves stand.
    let door_lo = [feet[0] - 1, feet[1], feet[2] - 3];
    let door_hi = [door_lo[0], door_lo[1] + 1, door_lo[2]];
    let bottom_meta = crate::meta::with_facing(0, crate::meta::Facing::North);
    for (cell, who, meta) in [
        (door_lo, AuthorKey::Local(1), bottom_meta),
        (door_hi, AuthorKey::Local(0), crate::use_edits::door_top_meta(bottom_meta)),
    ] {
        hg.state.world.place_player_block_as(cell[0], cell[1], cell[2], block::OAK_DOOR, Some(&who));
        hg.state.world.set_meta((cell[0], cell[1], cell[2]), meta);
    }
    hg.state.toast = None;
    assert!(hg.state.commons_blocks_local_edit(1, door_lo), "the guest's own half is refused for the member's");
    aim_block(&mut hg, 1, door_lo);
    hold_break(&mut hg, 1, 600, |hg| toast(hg).is_some() || block_at(hg, door_lo) != block::OAK_DOOR);
    assert_eq!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST));
    assert_eq!(block_at(&hg, door_lo), block::OAK_DOOR, "the guest's half stands");
    assert_eq!(block_at(&hg, door_hi), block::OAK_DOOR, "and the member's");

    // The control: the founder seat breaks the same block the guest was refused.
    hg.state.toast = None;
    aim_block(&mut hg, 0, theirs);
    hold_break(&mut hg, 0, 600, |hg| block_at(hg, theirs) != block::STONE);
    assert_eq!(block_at(&hg, theirs), block::AIR, "the founder seat broke it");
    assert_ne!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST));

    // Outside a place (a world with no pace) and in Creative, nothing is protected.
    hg.state.world.place_player_block_as(theirs[0], theirs[1], theirs[2], block::STONE, Some(&AuthorKey::Local(0)));
    hg.state.world.pace = 0;
    assert!(!hg.state.commons_blocks_local_edit(1, theirs), "no pace, no place");
    hg.state.world.pace = 2;
    assert!(hg.state.commons_blocks_local_edit(1, theirs));
    hg.state.set_play_mode(PlayMode::Creative);
    assert!(!hg.state.commons_blocks_local_edit(1, theirs), "Creative bypasses it");
}

/// Second review of B3 — the local door cleanup clears exactly the companion the guest rule was asked
/// about. A stamped pair can carry equal half bits (a Plan stores no half metadata): a door above
/// another door whose half bit is the same is no companion, so a guest breaking its own lower door
/// leaves the member's neighbour standing, and its author.
/// Review of B4a — in both modes: the Creative break arm clears the same one companion (the preflight's
/// `door_other`), not whatever door stands above.
fn guest_seat_door_neighbour(routing: LocalRouting, tag: &str, creative: bool) {
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    hg.logical_ticks(2);
    let lo = [feet[0] - 1, feet[1], feet[2] - 3];
    let hi = [lo[0], lo[1] + 1, lo[2]];
    let bottom_meta = crate::meta::with_facing(0, crate::meta::Facing::North);
    for (cell, who) in [(lo, AuthorKey::Local(1)), (hi, AuthorKey::Local(0))] {
        hg.state.world.place_player_block_as(cell[0], cell[1], cell[2], block::OAK_DOOR, Some(&who));
        hg.state.world.set_meta((cell[0], cell[1], cell[2]), bottom_meta);
    }
    assert_eq!(hg.state.pair_companion_of(lo), None, "equal half bits: the upper door is no companion");
    if creative {
        hg.state.set_play_mode(PlayMode::Creative);
    }
    hg.state.toast = None;
    aim_block(&mut hg, 1, lo);
    hold_break(&mut hg, 1, 600, |hg| block_at(hg, lo) != block::OAK_DOOR);
    assert_eq!(block_at(&hg, lo), block::AIR, "the guest broke its own door");
    assert_eq!(block_at(&hg, hi), block::OAK_DOOR, "the member's neighbour stands");
    assert_eq!(hg.state.world.author_at(hi[0], hi[1], hi[2]), Some(&AuthorKey::Local(0)), "with its author");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_guest_seats_door_break_leaves_a_neighbour_that_is_no_companion() {
    guest_seat_door_neighbour(LocalRouting::Standalone, "door-neighbour-standalone", false);
    guest_seat_door_neighbour(LocalRouting::SoloHosted, "door-neighbour-solo", false);
    guest_seat_door_neighbour(LocalRouting::Standalone, "door-neighbour-standalone-creative", true);
    guest_seat_door_neighbour(LocalRouting::SoloHosted, "door-neighbour-solo-creative", true);
}

/// Tier 3 S2 (T §7.2) — the deed hooks through the real local arms: a guest seat's placement makes its
/// row and fills its seen set (the placement arm); the founder seat's break of that block marks it kept
/// just before it goes (the break arm), and of a guest's door both halves (the local door break).
fn deed_hooks(routing: LocalRouting, tag: &str) {
    use crate::places::standing::DeedKind;
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    hg.logical_ticks(2);
    let guest = AuthorKey::Local(1);
    let seen = |hg: &HeadlessGame, cell: [i32; 3]| {
        place_of(hg, hearth).and_then(|p| p.pending.get(&AuthorKey::Local(1))).map(|r| {
            let c = (cell[0], cell[1], cell[2]);
            (r.seen.contains(DeedKind::Built, c), r.seen.is_kept(DeedKind::Built, c))
        })
    };

    // The guest seat places a block: the row and the seen cell.
    let spot = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 1, ItemStack::new_block(block::STONE, 8));
    aim_floor(&mut hg, 1, spot);
    use_press(&mut hg, 1);
    assert_eq!(block_at(&hg, spot), block::STONE, "the guest seat's block landed");
    assert_eq!(hg.state.world.author_at(spot[0], spot[1], spot[2]), Some(&guest));
    assert!(place_of(&hg, hearth).unwrap().pending.contains_key(&guest), "the placement made its row");
    assert_eq!(seen(&hg, spot), Some((true, false)), "and the cell is seen, not kept");

    // The founder seat breaks it: kept just before it goes.
    aim_block(&mut hg, 0, spot);
    hold_break(&mut hg, 0, 600, |hg| block_at(hg, spot) != block::STONE);
    assert_eq!(block_at(&hg, spot), block::AIR, "the founder seat's break landed");
    assert_eq!(seen(&hg, spot), Some((true, true)), "kept");

    // The guest seat places a door by the real arm: both halves are its own and seen.
    let lo = [feet[0] - 1, feet[1], feet[2] - 3];
    let hi = [lo[0], lo[1] + 1, lo[2]];
    hold(&mut hg, 1, ItemStack::new_block(block::OAK_DOOR, 2));
    aim_floor(&mut hg, 1, lo);
    use_press(&mut hg, 1);
    assert_eq!((block_at(&hg, lo), block_at(&hg, hi)), (block::OAK_DOOR, block::OAK_DOOR), "the door stands");
    for cell in [lo, hi] {
        assert_eq!(hg.state.world.author_at(cell[0], cell[1], cell[2]), Some(&guest), "{cell:?} is the guest's");
        assert_eq!(seen(&hg, cell), Some((true, false)), "{cell:?} is seen");
    }
    // Torn down by the founder seat: both halves kept.
    aim_block(&mut hg, 0, lo);
    hold_break(&mut hg, 0, 600, |hg| block_at(hg, lo) != block::OAK_DOOR);
    assert_eq!((block_at(&hg, lo), block_at(&hg, hi)), (block::AIR, block::AIR), "the door is gone");
    assert_eq!((seen(&hg, lo), seen(&hg, hi)), (Some((true, true)), Some((true, true))), "both halves kept");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seats_placement_and_break_feed_the_deed_hooks() {
    deed_hooks(LocalRouting::Standalone, "deeds-standalone");
    deed_hooks(LocalRouting::SoloHosted, "deeds-solo");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_guest_seat_cannot_break_a_members_block() {
    guest_seat_rule(LocalRouting::Standalone, "guest-standalone");
    guest_seat_rule(LocalRouting::SoloHosted, "guest-solo");
}

/// Review of B3 — the guest rule covers harvesting and retrieving: a guest seat's bucket on a hive
/// another seat placed in the place takes no honey and is not used up, and its click on that seat's
/// Latent Print lifts no Plan and leaves the block standing; the guest's own hive and print, and a
/// hive nobody placed, are its to use as ever.
fn guest_seat_harvest(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hg.logical_ticks(2);
    let hive = [feet[0], feet[1], feet[2] - 3];
    let print = [feet[0] + 1, feet[1], feet[2] - 3];
    let w = &mut hg.state.world;
    w.place_player_block_as(hive[0], hive[1], hive[2], block::BEE_HIVE, Some(&AuthorKey::Local(0)));
    w.insert_hive((hive[0], hive[1], hive[2]), crate::bee_hive::HiveData { bees_inside: 0, honey_level: 3 });
    w.place_player_block_as(print[0], print[1], print[2], block::LATENT_PRINT, Some(&AuthorKey::Local(0)));
    w.insert_latent_print((print[0], print[1], print[2]), crate::latent_print::LatentPrintData::new(crate::plan::PlanData::debug_3x3_stone()));

    // Seat 1, a guest, with a bucket: the hive keeps its honey and the bucket is not used up.
    hold(&mut hg, 1, ItemStack::new_material(MaterialId::Bucket, 1));
    hg.state.toast = None;
    aim_block(&mut hg, 1, hive);
    use_press(&mut hg, 1);
    hg.logical_ticks(2);
    assert_eq!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST));
    assert_eq!(hg.state.world.hive_at((hive[0], hive[1], hive[2])).map(|h| h.honey_level), Some(3), "no honey taken");
    assert_eq!(held_count(&hg, 1), Some(1), "the bucket is not used up");

    // Its click on the member's Latent Print, empty-handed: no Plan, and the block stands.
    hg.state.players[1].inventory.set_slot(0, None);
    hg.state.toast = None;
    aim_block(&mut hg, 1, print);
    use_press(&mut hg, 1);
    hg.logical_ticks(2);
    assert_eq!(toast(&hg).as_deref(), Some(crate::authorship::SOMEONE_ELSE_BUILT_TOAST));
    assert_eq!(block_at(&hg, print), block::LATENT_PRINT, "the print stands");
    assert!(hg.state.players[1].inventory.slots_iter().flatten().all(|s| !matches!(s.item, crate::item::Item::Plan(_))), "no Plan was lifted");

    // The controls: the founder seat harvests that hive, and lifts that print.
    hold(&mut hg, 0, ItemStack::new_material(MaterialId::Bucket, 1));
    hg.state.toast = None;
    aim_block(&mut hg, 0, hive);
    use_press(&mut hg, 0);
    hg.logical_ticks(2);
    assert_eq!(hg.state.world.hive_at((hive[0], hive[1], hive[2])).map(|h| h.honey_level), Some(2), "the founder seat took a jar");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_guest_seat_cannot_harvest_a_members_hive_or_lift_its_print() {
    guest_seat_harvest(LocalRouting::Standalone, "harvest-standalone");
    guest_seat_harvest(LocalRouting::SoloHosted, "harvest-solo");
}

// ── Tier 3 S2 step B4b: the Shelf hook, Feasted and the standing_deeds choice for a local seat ──

/// A guest seat's gift to a Commons Shelf through the real local container window, and its feast
/// for the founder seat, both noted; the founder's own transfer and share make no row. The host's
/// `standing_deeds` choice reaches the world's table each tick.
fn local_shelf_and_feast(routing: LocalRouting, tag: &str) {
    use crate::container_window::ContainerClick;
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hg.logical_ticks(2);
    let guest = AuthorKey::Local(1);
    let row = |hg: &HeadlessGame| place_of(hg, hearth).and_then(|p| p.pending.get(&guest)).cloned();

    // The shelf: seat 1 opens it and gives four.
    let shelf = [feet[0] + 3, feet[1], feet[2]];
    let pos = (shelf[0], shelf[1], shelf[2]);
    hg.state.world.set_block(pos.0, pos.1, pos.2, block::COMMONS_SHELF);
    hg.state.world.insert_chest(pos, crate::chest::ChestData::for_tier(crate::chest::ChestTier::Shelf));
    hg.state.players[1].inventory.set_slot(10, Some(ItemStack::new_block(block::STONE, 4)));
    hg.state.players[1].open_chest = Some(pos);
    hg.state.test_hud_click = Some(crate::handover_game::TestHudClick::Chest(ContainerClick::Deposit { slot: 10, all: true }));
    hg.frames(2);
    let on_shelf: u32 = hg.state.world.chest_at(pos).unwrap().slots.iter().flatten().map(|s| u32::from(s.count)).sum();
    assert_eq!(on_shelf, 4, "the gift is on the Shelf");
    assert_eq!(row(&hg).map(|r| (r.gave_net, r.earned)), Some((4, 0)), "the local window's transfer made the row with the net");
    // The founder seat's own transfer makes no row for it.
    hg.state.players[1].open_chest = None;
    hg.state.players[0].inventory.set_slot(10, Some(ItemStack::new_block(block::STONE, 4)));
    hg.state.players[0].open_chest = Some(pos);
    hg.state.test_hud_click = Some(crate::handover_game::TestHudClick::Chest(ContainerClick::Deposit { slot: 10, all: true }));
    hg.frames(2);
    assert!(place_of(&hg, hearth).unwrap().pending.get(&AuthorKey::Local(0)).is_none(), "a person of the place makes no row");
    hg.state.players[0].open_chest = None;

    // The feast: the guest seat holds, the founder seat is its guest.
    let table = [feet[0], feet[1], feet[2] + 3];
    hg.state.world.set_block(table[0], table[1], table[2], block::FEAST_TABLE);
    hg.state.world.set_block(table[0], table[1] + 1, table[2], block::AIR);
    hold(&mut hg, 1, ItemStack::new_material(MaterialId::Bread, 8));
    assert!(hg.state.use_feast_table(1, table), "the feast is held");
    assert_eq!(row(&hg).map(|r| r.earned & crate::places::standing::DEED_FEASTED), Some(crate::places::standing::DEED_FEASTED));
    assert!(place_of(&hg, hearth).unwrap().pending.get(&AuthorKey::Local(0)).is_none(), "the founder seat's share makes no row");

    // The host's choice, written into the world's table every tick.
    assert_eq!(hg.state.world.places.standing_deeds, 2, "the default");
    hg.state.standing_deeds = 4;
    hg.logical_ticks(2);
    assert_eq!(hg.state.world.places.standing_deeds, 4, "the panel's choice reaches the table the step reads");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_local_seats_shelf_gift_and_feast_are_deeds_and_the_deed_choice_reaches_the_world() {
    local_shelf_and_feast(LocalRouting::Standalone, "gave-standalone");
    local_shelf_and_feast(LocalRouting::SoloHosted, "gave-solo");
}

// ── Tier 3 S2 step B4fc: the review of B4b (a departed guest, the switch to Creative, a frame's clicks) ──

/// A joiner's body on the lent server beside the host's seats: verified by `[key; 32]`, in the
/// world, standing at `at`. Returns its server slot.
fn inject_joiner(hg: &mut HeadlessGame, key: u8, name: &str, at: Vec3) -> usize {
    let hs = hg.state.hosted_server.as_mut().expect("a local authority");
    let mut sp = crate::server::ServerPlayer::new(at);
    sp.server_simulated = true;
    sp.connected = true;
    sp.awaiting_join = false;
    sp.verified_pubkey = Some([key; 32]);
    sp.display_name = name.to_string();
    hs.server.players.push(sp);
    hs.server.players.len() - 1
}

/// The host client's render snapshot of a joiner (`remote_players`), as the last tick left it.
fn snapshot_joiner(hg: &mut HeadlessGame, slot: usize, at: Vec3) {
    use crate::protocol::{item_kind, HeldWire, PlayerState};
    hg.state.remote_players.push(PlayerState {
        player_index: slot as u32,
        x: at.x,
        y: at.y,
        z: at.z,
        yaw: 0.0,
        pitch: 0.0,
        health: 20.0,
        held_kind: item_kind::EMPTY,
        held_id: 0,
        anim_state: 0,
        flags: 0,
        skin_key: 0,
        held_tool: HeldWire::NO_TOOL,
        off_kind: item_kind::EMPTY,
        off_id: 0,
        off_tool: HeldWire::NO_TOOL,
    });
}

/// A Feast Table at `table` with air above it.
fn set_table(hg: &mut HeadlessGame, table: [i32; 3]) {
    hg.state.world.set_block(table[0], table[1], table[2], block::FEAST_TABLE);
    hg.state.world.set_block(table[0], table[1] + 1, table[2], block::AIR);
}

/// The host's seat holds a Feast beside a Place while two verified joiners stand at the table, and one of
/// them disconnects in the tick: the server has released its body, the host client's render snapshot still
/// lists it. The Feast is fed by what the server holds now: the joiner who stayed has a share and Feasted,
/// the one who left has neither, and the marker counts one guest.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_local_feast_feeds_only_the_joiners_the_server_still_holds() {
    let (mut hg, feet) = boot("feast-left", LocalRouting::SoloHosted);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    hg.logical_ticks(2);
    let table = [feet[0], feet[1], feet[2] + 3];
    set_table(&mut hg, table);
    let near = Vec3::new(table[0] as f32 + 0.5, table[1] as f32, table[2] as f32 + 1.5);
    let stayed = inject_joiner(&mut hg, 0x71, "Stayer", near);
    let left = inject_joiner(&mut hg, 0x72, "Leaver", near);
    for slot in [stayed, left] {
        snapshot_joiner(&mut hg, slot, near);
    }
    hg.state.hosted_server.as_mut().unwrap().server.players[left].connected = false;
    hold(&mut hg, 0, ItemStack::new_material(MaterialId::Bread, 8));
    assert!(hg.state.use_feast_table(0, table), "the feast is held for the joiner who stayed");
    assert_eq!(hg.state.world.get_block(table[0], table[1], table[2]), block::FEAST_MARKER);
    assert_eq!(hg.state.world.meta_at(table[0], table[1], table[2]), 1, "one guest: the joiner who left is not fed");
    let npub = |k: u8| AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&[k; 32]));
    let place = place_of(&hg, hearth).expect("the Place stands");
    assert_eq!(
        place.pending.get(&npub(0x71)).map(|r| r.earned & crate::places::standing::DEED_FEASTED),
        Some(crate::places::standing::DEED_FEASTED),
        "the joiner who stayed feasted"
    );
    assert!(place.pending.get(&npub(0x72)).is_none(), "the joiner who left earned nothing: {:?}", place.pending.keys().collect::<Vec<_>>());
}

/// Seat 1 holds a Feast beside a Place founded by seat 0, in Survival (a control: the deed is made) or
/// after a switch to Creative with no tick between the switch and the Feast (no deed: nothing was paid).
fn guest_seat_feast(creative: bool, tag: &str) -> Option<u8> {
    let (mut hg, feet) = boot(tag, LocalRouting::Standalone);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    hg.logical_ticks(2);
    let table = [feet[0], feet[1], feet[2] + 3];
    set_table(&mut hg, table);
    hold(&mut hg, 1, ItemStack::new_material(MaterialId::Bread, 8));
    if creative {
        hg.state.set_play_mode(PlayMode::Creative);
    }
    assert!(hg.state.use_feast_table(1, table), "the feast is held");
    place_of(&hg, hearth).and_then(|p| p.pending.get(&AuthorKey::Local(1))).map(|r| r.earned & crate::places::standing::DEED_FEASTED)
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_feast_held_between_a_switch_to_creative_and_the_next_tick_is_no_deed() {
    assert_eq!(guest_seat_feast(false, "creative-control"), Some(crate::places::standing::DEED_FEASTED), "in Survival the Feast is a deed");
    assert_eq!(guest_seat_feast(true, "creative-switch"), None, "in Creative nothing is paid and nothing is earned");
}

/// The local Shelf hook runs after each committed click: two one-item deposits in one frame are two
/// transfers, and a frame whose deposit and withdrawal cancel still makes its row's day and closes the
/// older one (the day's net is 0 but the row is of the new day).
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_local_shelf_hook_counts_every_click_of_a_frame() {
    use crate::container_window::ContainerClick;
    use crate::handover_game::TestHudClick;
    let (mut hg, feet) = boot("shelf-clicks", LocalRouting::Standalone);
    add_seat_1(&mut hg);
    let hearth = [feet[0] - 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    hg.logical_ticks(2);
    let guest = AuthorKey::Local(1);
    let row = |hg: &HeadlessGame| place_of(hg, hearth).and_then(|p| p.pending.get(&guest)).cloned();
    let pos = (feet[0] + 3, feet[1], feet[2]);
    hg.state.world.set_block(pos.0, pos.1, pos.2, block::COMMONS_SHELF);
    hg.state.world.insert_chest(pos, crate::chest::ChestData::for_tier(crate::chest::ChestTier::Shelf));
    hg.state.players[1].inventory.set_slot(10, Some(ItemStack::new_block(block::STONE, 10)));
    hg.state.players[1].open_chest = Some(pos);
    let deposit_one = ContainerClick::Deposit { slot: 10, all: false };
    // Day 0: two one-item deposits in one frame.
    hg.state.test_hud_click = Some(TestHudClick::Chests(vec![deposit_one.clone(), deposit_one.clone()]));
    hg.frames(1);
    assert_eq!(row(&hg).map(|r| (r.gave_day, r.gave_net)), Some((0, 2)), "two transfers of one, in one frame");
    // Day 1: a deposit and a withdrawal in one frame net to nothing, but the row is of day 1 and day 0 is closed.
    hg.state.tick_counter = 24_000 + 3;
    let withdraw_one = ContainerClick::Withdraw { slot: 0, all: false };
    hg.state.test_hud_click = Some(TestHudClick::Chests(vec![deposit_one, withdraw_one]));
    hg.frames(1);
    let r = row(&hg).expect("the row");
    assert_eq!((r.gave_day, r.gave_net), (1, 0), "the cancelling frame still closed day 0 and opened day 1");
}

// ── Tier 3 S3 step C2 — the Works blocks at the local arms ─────────────────────────────────────

/// The Stone Mill's one placement rule at the local place arm (the toast, nothing taken, the same arm a
/// joined client preflights with), the record and device a placement makes, and the break rule at the
/// local break arm: a guest seat is refused with its line, the founder breaks it, and the break takes
/// the device and the record with it.
fn works_at_the_local_arms(routing: LocalRouting, tag: &str) {
    use crate::places::works::TOAST_NEEDS_NATURAL_STONE;
    let (mut hg, feet) = boot(tag, routing);
    add_seat_1(&mut hg);
    let cell = [feet[0], feet[1], feet[2] - 3];
    let under = (cell[0], cell[1] - 1, cell[2]);
    let at = (cell[0], cell[1], cell[2]);
    hold(&mut hg, 0, ItemStack::new_block(block::STONE_MILL, 4));

    // Over stone a player placed: refused before the item is taken.
    hg.state.world.set_placed(under.0, under.1, under.2, true);
    hg.state.toast = None;
    aim_floor(&mut hg, 0, cell);
    use_press(&mut hg, 0);
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_NEEDS_NATURAL_STONE));
    assert_eq!(block_at(&hg, cell), block::AIR, "nothing went down");
    assert_eq!(held_count(&hg, 0), Some(4), "and nothing was taken");
    assert!(hg.state.world.places.machines.is_empty());

    // Over natural stone: placed, with its device and a fresh record.
    hg.state.world.set_placed(under.0, under.1, under.2, false);
    hg.state.toast = None;
    aim_floor(&mut hg, 0, cell);
    use_press(&mut hg, 0);
    assert_eq!(block_at(&hg, cell), block::STONE_MILL);
    assert_eq!(held_count(&hg, 0), Some(3));
    assert_eq!(hg.state.world.places.machines.get(&at), Some(&crate::places::works::fresh(crate::places::works::STONE_MILL_KIND)));
    assert_eq!(hg.state.world.power_device_at(at).map(|d| d.kind), Some(crate::power::PowerDeviceKind::StoneMill));

    // A Place round it: seat 0 founds it, so seat 1 is a guest.
    let hearth = [feet[0] + 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hg.logical_ticks(2);
    hg.state.toast = None;
    aim_block(&mut hg, 1, cell);
    hold_break(&mut hg, 1, 3000, |hg| toast(hg).is_some() || block_at(hg, cell) != block::STONE_MILL);
    assert_eq!(toast(&hg).as_deref(), Some(TOAST_GUEST), "a guest is told only the place's people may");
    assert_eq!(block_at(&hg, cell), block::STONE_MILL, "the mill stands");
    assert!(hg.state.world.places.machines.contains_key(&at) && hg.state.world.power_device_at(at).is_some());

    // The founder breaks it, and it takes its record and device.
    hg.state.toast = None;
    aim_block(&mut hg, 0, cell);
    hold_break(&mut hg, 0, 3000, |hg| block_at(hg, cell) != block::STONE_MILL);
    assert_eq!(block_at(&hg, cell), block::AIR, "the founder broke it");
    assert!(hg.state.world.places.machines.is_empty(), "the record went with it");
    assert!(hg.state.world.power_device_at(at).is_none(), "and the device");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_stone_mill_needs_natural_stone_and_a_guest_cannot_break_a_mill() {
    for routing in both_routings() {
        works_at_the_local_arms(routing, if matches!(routing, LocalRouting::Standalone) { "works-standalone" } else { "works-solo-hosted" });
    }
}

/// Tier 3 S3 (T §6.2) — the real local arms: a log placed where the place gives wood free takes
/// nothing from the stack and is marked free, a break by hand of it drops nothing, and the same log
/// placed once the place is short is paid (one taken) and drops itself.
fn free_at_the_local_arms(routing: LocalRouting, tag: &str) {
    let (mut hg, feet) = boot(tag, routing);
    let hearth = [feet[0] + 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(2));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hg.logical_ticks(2);
    let rungs = |hg: &mut HeadlessGame, on: bool| {
        for p in hg.state.world.places.places.values_mut() {
            p.life_known = true;
            p.life = 1000;
            for r in 0..4 {
                p.rungs[r] = RungState { progress: if on { FULL } else { 0 }, plentiful: on };
            }
        }
    };
    let cell = [feet[0], feet[1], feet[2] - 3];
    let at = (cell[0], cell[1], cell[2]);
    for free in [true, false] {
        rungs(&mut hg, free);
        hold(&mut hg, 0, ItemStack::new_block(block::OAK_LOG, 4));
        hg.state.toast = None;
        aim_floor(&mut hg, 0, cell);
        use_press(&mut hg, 0);
        assert_eq!(block_at(&hg, cell), block::OAK_LOG, "free {free}: placed");
        assert_eq!(held_count(&hg, 0), Some(if free { 4 } else { 3 }), "free {free}: a free log takes nothing");
        assert_eq!(hg.state.world.is_free_cell(at.0, at.1, at.2), free);
        aim_block(&mut hg, 0, cell);
        hold_break(&mut hg, 0, 3000, |hg| block_at(hg, cell) != block::OAK_LOG);
        assert_eq!(block_at(&hg, cell), block::AIR, "free {free}: broken");
        assert_eq!(held_count(&hg, 0), Some(4), "free {free}: a free log drops nothing, a paid one drops itself");
        assert!(!hg.state.world.is_free_cell(at.0, at.1, at.2));
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_free_block_takes_nothing_and_drops_nothing_at_the_local_arms() {
    for routing in both_routings() {
        free_at_the_local_arms(routing, if matches!(routing, LocalRouting::Standalone) { "free-standalone" } else { "free-solo-hosted" });
    }
}


#[test]
#[ignore = "needs a GPU adapter for the block atlas"]
fn game_harness_free_placement_with_auto_refill_standalone() {
    let (mut hg, feet) = boot("free-refill", LocalRouting::Standalone);
    let hearth = [feet[0] + 3, feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    let key = key_of(hearth);
    pin(&mut hg, key, true);
    hg.state.world.places.places.get_mut(&key).unwrap().rungs[1] =
        RungState { progress: FULL, plentiful: true };

    hold(&mut hg, 0, ItemStack::new_block(block::OAK_LOG, 1));
    hg.state.players[0].inventory.set_slot(9, Some(ItemStack::new_block(block::OAK_LOG, 8)));
    let before = hg.state.players[0].inventory.raw_slots().clone();
    for cell in [[feet[0], feet[1], feet[2] - 3], [feet[0] - 2, feet[1], feet[2] - 3]] {
        aim_floor(&mut hg, 0, cell);
        use_press(&mut hg, 0);
        let [x, y, z] = cell;
        assert_eq!(block_at(&hg, cell), block::OAK_LOG);
        assert!(hg.state.world.is_free_cell(x, y, z));
        assert_eq!(hg.state.players[0].inventory.raw_slots().clone(), before);
    }
    assert_eq!(hg.state.place_edges.free_note(0, web_time::Instant::now()),
        Some("Wood is plentiful here: placing it uses none of yours."));
}

/// One stance, two adjacent floor faces. Read the actual words before
/// each press, then check what the placement did to both bag and cell.
#[test]
#[ignore = "needs a GPU adapter for the block atlas"]
fn game_harness_boundary_hint_matches_actual_placement_on_both_sides() {
    for routing in both_routings() {
        let (mut hg, feet) = boot(&format!("boundary-{routing:?}"), routing);
        let hearth = [feet[0], feet[1], feet[2] - 3];
        hold(&mut hg, 0, hearth_stack(1));
        place_hearth_by_click(&mut hg, 0, hearth);
        let key = key_of(hearth);
        let edge = (key.cx + crate::places::state::FOOTPRINT as i32 / 2 + 1) * crate::chunk::CHUNK_SIZE as i32;
        stand_on_pad(&mut hg, 0, [edge - 1, feet[1], feet[2]]);
        hg.state.show_objective = false;
        hg.state.input.cursor_captured = true;
        hold(&mut hg, 0, ItemStack::new_block(block::OAK_PLANKS, 3));
        for (x, free, line) in [
            (edge, false, "Placing here uses one block"),
            (edge - 1, true, "Placing here uses no blocks"),
        ] {
            pin(&mut hg, key, true);
            hg.state.world.places.places.get_mut(&key).unwrap().rungs[1] =
                RungState { progress: FULL, plentiful: true };
            let at = [x, feet[1], feet[2] - 3];
            hg.state.players[0].place_cooldown = 0;
            hg.state.toast = None;
            aim_floor(&mut hg, 0, at);
            hg.frames(3);
            assert!(shown_at(&hg, line).is_some(), "{routing:?} at {at:?}, painted {:?}", painted(&hg));
            assert_eq!(hg.state.place_edges.free_note(0, web_time::Instant::now()), None);
            assert_eq!(held_count(&hg, 0), Some(if free { 2 } else { 3 }));
            use_press(&mut hg, 0);
            assert_eq!(block_at(&hg, at), block::OAK_PLANKS);
            assert_eq!(hg.state.world.is_free_cell(at[0], at[1], at[2]), free);
            assert_eq!(held_count(&hg, 0), Some(2));
            assert_eq!(hg.state.place_edges.free_note(0, web_time::Instant::now()).is_some(), free);
        }
    }
}

fn hamlet_for_quiet_nights(hg: &mut HeadlessGame, hearth: [i32; 3]) {
    let key = key_of(hearth);
    pin(hg, key, true);
    for rung in &mut hg.state.world.places.places.get_mut(&key).unwrap().rungs[1..3] {
        *rung = RungState { progress: FULL, plentiful: true };
    }
}

#[test]
#[ignore = "needs a GPU adapter for the block atlas"]
fn game_harness_a_standalone_seat_is_not_chased_in_a_hamlet() {
    use crate::entity;
    use crate::mob::MobType;
    use crate::mob_ai::{AiState, MobAi};

    let (mut hg, feet) = boot("quiet-night-chase", LocalRouting::Standalone);
    let hearth = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    let mob_pos = hg.state.players[0].player.pos + Vec3::X * 2.5;
    let mob = entity::spawn_mob(&mut hg.state.ecs, MobType::Brigand, mob_pos);
    hg.state.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 0 };
    hg.logical_ticks(1);
    assert!(matches!(hg.state.ecs.get::<&MobAi>(mob).unwrap().state, AiState::Chase));
    hamlet_for_quiet_nights(&mut hg, hearth);
    hg.logical_ticks(1);
    assert!(!matches!(hg.state.ecs.get::<&MobAi>(mob).unwrap().state, AiState::Chase));
}

pub(super) fn verify_hamlet_death(routing: LocalRouting) {
    let (mut hg, feet) = boot("quiet-night-death", routing);
    let hearth = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, hearth);
    assert_eq!(block_at(&hg, hearth), block::HEARTH);
    hamlet_for_quiet_nights(&mut hg, hearth);

    let offhand = ItemStack::new_block(block::TORCH, 2);
    let bag = ItemStack::new_block(block::STONE, 7);
    let before = hg.state.players[0].player.pos;
    let seat = &mut hg.state.players[0];
    seat.spawn_pos = before;
    seat.inventory.set_slot(0, Some(bag.clone()));
    seat.offhand = Some(offhand.clone());
    seat.player.velocity = Vec3::X;
    seat.combat.die(crate::survival::DamageCause::Generic);

    let reports = hg.logical_ticks(5);
    assert!(reports.iter().all(|r| r.faults.is_empty()));
    assert_eq!(hg.state.players[0].player.pos, before, "the dead seat does not drift");
    assert_eq!(hg.state.players[0].death_kept_at_hearth, Some(true));
    assert!(hg.state.world.iter_graves().next().is_none());
    assert!(hg.state.ecs.query::<&crate::entity::ItemEntity>().iter().next().is_none());
    assert!(hg.state.world.waypoints.iter().all(|p| p.kind != crate::waypoint::WaypointKind::Death));
    assert_eq!(hg.state.players[0].inventory.slot(0), Some(&bag));
    assert_eq!(hg.state.players[0].offhand, Some(offhand));
    assert!(hg.state.players[0].combat.request_respawn());
    hg.logical_ticks(1);
    assert!(!hg.state.players[0].combat.dead);
    let [x, y, z] = hearth;
    assert_eq!(hg.state.players[0].player.pos, Vec3::new(x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5));
    assert!(hg.state.players[0].hearth_return.is_none());
}

#[test]
#[ignore = "needs a GPU adapter for the block atlas"]
fn game_harness_a_standalone_safe_death_keeps_the_inventory() {
    verify_hamlet_death(LocalRouting::Standalone);
}

#[test]
#[ignore = "needs a GPU adapter for the block atlas"]
fn game_harness_joined_map_marks_only_a_confirmed_grave() {
    use crate::remote_client::{OwnLifeEvent, RemoteClient, build_join_request_guest};
    use crate::waypoint::WaypointKind;

    let (mut hg, _) = boot("quiet-night-joined-marker", LocalRouting::Standalone);
    let (_server_transport, client_transport) = crate::transport::channel_pair();
    let mut client = RemoteClient::from_transport(
        Box::new(client_transport), build_join_request_guest("Traveller", 0), None,
    );
    // An authority can already have a Hamlet while the joined view still
    // knows nothing of it. The death report alone gives no map location.
    client.pending_life_events.push(OwnLifeEvent::Died(crate::survival::DamageCause::Generic, None));
    hg.state.remote_client = Some(client);
    hg.state.handover_test_network_receive();
    assert!(hg.state.players[0].combat.just_died);
    hg.logical_ticks(1);
    assert!(!hg.state.players[0].combat.just_died);
    assert!(hg.state.world.waypoints.iter().all(|p| p.kind != WaypointKind::Death));

    // For a death that had a grave, possibly displaced from the death cell,
    // the reported cell is the marker's position.
    let grave = [22, 71, 24];
    hg.state.remote_client.as_mut().unwrap().pending_life_events.push(OwnLifeEvent::GraveAt(grave));
    hg.state.handover_test_network_receive();
    let markers: Vec<_> = hg.state.world.waypoints.iter()
        .filter(|p| p.kind == WaypointKind::Death)
        .map(|p| p.pos)
        .collect();
    assert_eq!(markers, [grave]);
}


// ── Tier 3 S5 step E1 — the Bloomery at the real arms ──────────────────────────────────────────

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

/// Aim seat 0 at the face of the block at `cell` that looks back at a seat standing south of it (+z).
fn aim_south_face(hg: &mut HeadlessGame, cell: [i32; 3]) {
    aim_seat(hg, 0, Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 1.0));
}

/// A Bloomery standing at `cell` in `w` as a placement leaves it: the block, its device and its record.
fn bloomery_in(w: &mut crate::world::World, cell: [i32; 3]) {
    let at = (cell[0], cell[1], cell[2]);
    w.set_block(at.0, at.1, at.2, block::BLOOMERY);
    w.insert_power_device(at, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Bloomery, crate::meta::Facing::North));
    crate::places::works::follow_block(w, at, block::AIR, block::BLOOMERY);
}

/// A joined seat (a real `GameState` and `RemoteClient` on a real dedicated server in `mode`) with a
/// Bloomery two blocks ahead of it in both worlds. Returns the game, the server, the joiner's slot and the
/// Bloomery's cell.
fn joined_bloomery(tag: &str, mode: crate::action_identity::InventoryMode) -> (HeadlessGame, crate::hosted_server::HostedServer, usize, [i32; 3]) {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode(&format!("{tag}-{mode:?}").to_lowercase(), mode);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let cell = [feet[0], feet[1], feet[2] - 2];
    bloomery_in(&mut server.server.world, cell);
    hg.state.world.set_block(cell[0], cell[1], cell[2], block::BLOOMERY);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert_eq!(hg.state.strict_window_connection(), mode == crate::action_identity::InventoryMode::Strict);
    (hg, server, slot, cell)
}

/// `stack` in hotbar slot 0 of both copies of the joined seat's window, the off-hand empty on both.
fn hold_joined(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, slot: usize, stack: ItemStack) {
    let p = &mut hg.state.players[0];
    p.hotbar_slot = 0;
    p.inventory.set_slot(0, Some(stack.clone()));
    p.offhand = None;
    let sp = &mut server.server.players[slot];
    sp.hotbar_slot = 0;
    sp.inventory.set_slot(0, Some(stack));
    sp.offhand = None;
}

fn joined_and_connected(hg: &HeadlessGame) -> bool {
    hg.state.joined() && hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_connected())
}

/// Every packet a joined client sends from now on, recorded on its own transport.
type Sent = std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>;

struct RecordingTransport {
    inner: Box<dyn crate::transport::ClientTransport>,
    sent: Sent,
}

impl crate::transport::ClientTransport for RecordingTransport {
    fn send_to_server(&self, data: &[u8]) {
        self.sent.lock().unwrap().push(data.to_vec());
        self.inner.send_to_server(data);
    }
    fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
        self.inner.try_recv_from_server()
    }
    fn channel_binding(&self) -> Option<[u8; 32]> {
        self.inner.channel_binding()
    }
    fn ws_host(&self) -> Option<String> {
        self.inner.ws_host()
    }
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
    fn close_text(&self) -> Option<String> {
        self.inner.close_text()
    }
    fn host_closed_link(&self) -> bool {
        self.inner.host_closed_link()
    }
}

fn record_sent(hg: &mut HeadlessGame) -> Sent {
    let sent: Sent = Default::default();
    let rec = sent.clone();
    hg.state.remote_client.as_mut().expect("joined").wrap_transport_for_test(|inner| Box::new(RecordingTransport { inner, sent: rec }));
    sent
}

/// The inputs the client sent, and every packet that asked for anything: any packet that is not an input,
/// and any input that carried an edit, a mined cell or a use.
fn sent_since(sent: &Sent) -> (usize, Vec<String>) {
    let mut inputs = 0;
    let mut requests = Vec::new();
    for pkt in sent.lock().unwrap().iter() {
        match crate::protocol::deserialize_header(pkt) {
            Some((crate::protocol::PacketType::ClientInput, payload)) => {
                inputs += 1;
                let input: crate::protocol::InputPacket = crate::protocol::safe_deserialize(payload).expect("an input");
                if !input.block_changes.is_empty() || !input.mined.is_empty() || !input.use_tags.is_empty() {
                    requests.push(format!("an input with edits {:?}, mined {:?}, uses {:?}", input.block_changes, input.mined, input.use_tags));
                }
            }
            Some((kind, _)) => requests.push(format!("{kind:?}")),
            None => requests.push("an unreadable packet".to_string()),
        }
    }
    (inputs, requests)
}

/// Decision 2: nobody fuels a Bloomery by hand. A right-click with coal on it (the other hand empty) is what
/// it is on any solid block: coal is not placeable, so nothing is placed, nothing leaves the bag, no request
/// is sent and no fuel reaches the machine. A local seat on both routings, and a joined seat in Mirror and
/// in Strict, whose session stays.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_right_click_with_coal_on_a_bloomery_takes_and_sends_nothing() {
    for routing in both_routings() {
        let (mut hg, feet) = boot(&format!("bloomery-coal-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        bloomery_in(&mut hg.state.world, cell);
        hold(&mut hg, 0, coal(2));
        hg.state.players[0].offhand = None;
        aim_block(&mut hg, 0, cell);
        use_press(&mut hg, 0);
        hg.frames(2);
        let why = format!("{routing:?}");
        assert_eq!(held_count(&hg, 0), Some(2), "{why}: the coal stays in the hand");
        assert_eq!(block_at(&hg, cell), block::BLOOMERY, "{why}: the Bloomery stands");
        assert_eq!(block_at(&hg, [cell[0], cell[1] + 1, cell[2]]), block::AIR, "{why}: nothing was placed above it");
        assert_eq!(block_at(&hg, [cell[0], cell[1], cell[2] + 1]), block::AIR, "{why}: nor in front of it");
        let d = hg.state.world.power_device_at((cell[0], cell[1], cell[2])).expect("its device");
        assert!(d.fuel.is_none(), "{why}: no fuel reached the machine");
    }
    for mode in [crate::action_identity::InventoryMode::Mirror, crate::action_identity::InventoryMode::Strict] {
        let (mut hg, mut server, slot, cell) = joined_bloomery("bloomery-coal", mode);
        hold_joined(&mut hg, &mut server, slot, coal(2));
        let sent = record_sent(&mut hg);
        aim_block(&mut hg, 0, cell);
        use_press(&mut hg, 0);
        for _ in 0..4 {
            harness_step(&mut server, &mut hg);
        }
        let why = format!("{mode:?}");
        // Review of the S5 diff, m11: what left the client, counted on its own transport, not read off queues.
        let (inputs, requests) = sent_since(&sent);
        assert!(inputs >= 4, "{why}: the client sent its inputs ({inputs}), so the count sees what it sends");
        assert!(requests.is_empty(), "{why}: no request left the client, only bare inputs: {requests:?}");
        assert_eq!(hg.state.joiner_actions.len(), 0, "{why}: no request recorded");
        let rc = hg.state.remote_client.as_ref().expect("joined");
        assert_eq!(rc.action_journal.as_ref().map_or(0, |j| j.len()), 0, "{why}: no typed action reserved");
        assert_eq!(hg.state.players[0].inventory.slot(0), Some(&coal(2)), "{why}: the client's bag is unchanged");
        assert_eq!(server.server.players[slot].inventory.slot(0), Some(&coal(2)), "{why}: and the server's copy");
        let at = (cell[0], cell[1], cell[2]);
        assert!(server.server.world.power_device_at(at).is_some_and(|d| d.fuel.is_none()), "{why}: no fuel on the authority");
        assert_eq!(server.server.world.get_block(cell[0], cell[1] + 1, cell[2]), block::AIR, "{why}: nothing placed");
        assert!(joined_and_connected(&hg), "{why}: the session stays");
    }
}

/// A chest and planks go against a Bloomery as against any solid block: the chest onto its top face (that is
/// how the fuel chest goes on), the planks onto its side, each taking one from the hand. The same three seats.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_chest_and_planks_place_against_a_bloomery_as_on_any_block() {
    for routing in both_routings() {
        let (mut hg, feet) = boot(&format!("bloomery-against-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        bloomery_in(&mut hg.state.world, cell);
        let (top, front) = ([cell[0], cell[1] + 1, cell[2]], [cell[0], cell[1], cell[2] + 1]);
        let why = format!("{routing:?}");
        hold(&mut hg, 0, ItemStack::new_block(block::CHEST, 2));
        aim_floor(&mut hg, 0, top);
        use_press(&mut hg, 0);
        assert_eq!(block_at(&hg, top), block::CHEST, "{why}: the chest is on top");
        assert_eq!(held_count(&hg, 0), Some(1), "{why}: one chest taken");
        hold(&mut hg, 0, ItemStack::new_block(block::OAK_PLANKS, 2));
        aim_south_face(&mut hg, cell);
        use_press(&mut hg, 0);
        assert_eq!(block_at(&hg, front), block::OAK_PLANKS, "{why}: the planks are against its side");
        assert_eq!(held_count(&hg, 0), Some(1), "{why}: one plank taken");
        assert_eq!(block_at(&hg, cell), block::BLOOMERY, "{why}: the Bloomery stands");
    }
    for mode in [crate::action_identity::InventoryMode::Mirror, crate::action_identity::InventoryMode::Strict] {
        let (mut hg, mut server, slot, cell) = joined_bloomery("bloomery-against", mode);
        let (top, front) = ([cell[0], cell[1] + 1, cell[2]], [cell[0], cell[1], cell[2] + 1]);
        let why = format!("{mode:?}");
        let on_server = |server: &crate::hosted_server::HostedServer, c: [i32; 3]| server.server.world.get_block(c[0], c[1], c[2]);
        let count = |inv: &crate::inventory::Inventory| inv.slot(0).map(|s| s.count);
        hold_joined(&mut hg, &mut server, slot, ItemStack::new_block(block::CHEST, 2));
        aim_floor(&mut hg, 0, top);
        use_press(&mut hg, 0);
        settle(&mut server, &mut hg);
        assert_eq!(on_server(&server, top), block::CHEST, "{why}: the chest is on top on the authority");
        assert_eq!((count(&hg.state.players[0].inventory), count(&server.server.players[slot].inventory)), (Some(1), Some(1)), "{why}: one chest taken on both copies");
        hold_joined(&mut hg, &mut server, slot, ItemStack::new_block(block::OAK_PLANKS, 2));
        aim_south_face(&mut hg, cell);
        use_press(&mut hg, 0);
        settle(&mut server, &mut hg);
        assert_eq!(on_server(&server, front), block::OAK_PLANKS, "{why}: the planks are against its side on the authority");
        assert_eq!((count(&hg.state.players[0].inventory), count(&server.server.players[slot].inventory)), (Some(1), Some(1)), "{why}: one plank taken on both copies");
        assert_eq!(on_server(&server, cell), block::BLOOMERY, "{why}: the Bloomery stands");
        assert!(joined_and_connected(&hg), "{why}: the session stays");
    }
}

/// T §5.6: a Bloomery a seat places by its real input has its device and a fresh record at once (checked
/// right after the press, before any machine step could sweep), and each local break arm, Survival's and
/// Creative's (separate branches), leaves neither. Both routings.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_player_placed_bloomery_gets_its_device_and_record_and_each_local_break_leaves_neither() {
    use crate::places::works::{fresh, BLOOMERY_KIND};
    for routing in both_routings() {
        let (mut hg, feet) = boot(&format!("bloomery-record-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        let at = (cell[0], cell[1], cell[2]);
        for creative in [false, true] {
            let why = format!("{routing:?}, creative {creative}");
            hg.state.set_play_mode(PlayMode::Survival);
            hold(&mut hg, 0, ItemStack::new_block(block::BLOOMERY, 2));
            aim_floor(&mut hg, 0, cell);
            use_press(&mut hg, 0);
            assert_eq!(block_at(&hg, cell), block::BLOOMERY, "{why}: placed");
            assert_eq!(hg.state.world.power_device_at(at).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Bloomery), "{why}: its device at once");
            assert_eq!(hg.state.world.places.machines.get(&at), Some(&fresh(BLOOMERY_KIND)), "{why}: and a fresh record at once");
            if creative {
                hg.state.set_play_mode(PlayMode::Creative);
            } else {
                hold(&mut hg, 0, pickaxe_stack());
            }
            aim_block(&mut hg, 0, cell);
            hold_break(&mut hg, 0, 3000, |hg| block_at(hg, cell) != block::BLOOMERY);
            assert_eq!(block_at(&hg, cell), block::AIR, "{why}: broken");
            assert!(hg.state.world.power_device_at(at).is_none(), "{why}: the break took the device");
            assert!(!hg.state.world.places.machines.contains_key(&at), "{why}: and the record");
        }
    }
}

// ── Tier 3 S5 step E2 — the Bloomery's cycle and fuel chest through the client ───────────────────────

fn leaves_stack(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_LEAVES, n)
}

/// A powered, fed Bloomery at `cell`: its Lever latched east of it, an unpowered Stone Mill four blocks east,
/// `fuel` in a chest above it and an opened empty chest below.
fn stocked_bloomery_in(w: &mut crate::world::World, cell: [i32; 3], fuel: ItemStack) {
    bloomery_in(w, cell);
    let lever = (cell[0] + 1, cell[1], cell[2]);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
    let mill = (cell[0] + 4, cell[1], cell[2]);
    w.set_block(mill.0, mill.1, mill.2, block::STONE_MILL);
    w.insert_power_device(mill, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, crate::meta::Facing::North));
    crate::places::works::follow_block(w, mill, block::AIR, block::STONE_MILL);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(fuel);
    w.set_block(cell[0], cell[1] + 1, cell[2], block::CHEST);
    w.insert_chest((cell[0], cell[1] + 1, cell[2]), chest);
    w.set_block(cell[0], cell[1] - 1, cell[2], block::CHEST);
    w.insert_chest((cell[0], cell[1] - 1, cell[2]), crate::chest::ChestData::new());
}

/// Units of `item` in the chest at `at`.
fn chest_units(hg: &HeadlessGame, at: (i32, i32, i32), item: &crate::item::Item) -> u32 {
    hg.state.world.chest_at(at).map_or(0, |c| c.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum())
}

/// The Bloomery's burn time left and its timer.
fn bloomery_burn(hg: &HeadlessGame, at: (i32, i32, i32)) -> (u32, u32) {
    let burn = hg.state.world.power_device_at(at).and_then(|d| d.fuel.as_ref()).map_or(0, |f| f.fuel_ticks_remaining);
    (burn, hg.state.world.places.machines[&at].timer)
}

/// The third execution (S5 plan, "Three executions"): the client's own, standalone (`GameState::tick` runs
/// the machine phase) and `--solo-hosted` (the local authority borrows the world at the early machine
/// boundary). Twenty leaves: the first ingot 396 ticks after the first draw (one phase a step), the twenty
/// taken, one ingot.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_bloomery_cycle_runs_through_the_client_in_both_routings() {
    let leaf = crate::item::Item::Block(block::OAK_LEAVES);
    let iron = crate::item::Item::Material(MaterialId::IronIngot);
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("bloomery-cycle-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        let at = (cell[0], cell[1], cell[2]);
        let (fuel, out) = ((at.0, at.1 + 1, at.2), (at.0, at.1 - 1, at.2));
        stocked_bloomery_in(&mut hg.state.world, cell, leaves_stack(20));
        let mut first = None;
        for _ in 0..8 {
            hg.logical_ticks(1);
            if chest_units(&hg, fuel, &leaf) < 20 {
                first = Some(hg.state.tick_counter);
                break;
            }
        }
        let t1 = first.unwrap_or_else(|| panic!("{why}: the first draw within two steps"));
        assert_eq!((chest_units(&hg, fuel, &leaf), bloomery_burn(&hg, at)), (19, (16, 4)), "{why}: one leaf, four burn ticks");
        let mut made = None;
        for _ in 0..400 {
            hg.logical_ticks(1);
            if chest_units(&hg, out, &iron) > 0 {
                made = Some(hg.state.tick_counter);
                break;
            }
        }
        let made = made.unwrap_or_else(|| panic!("{why}: an ingot"));
        assert_eq!(made, t1 + 396, "{why}: the first ingot 396 ticks after the first draw");
        let stamp = hg.state.world.places.machines[&at].last_output_tick.unwrap_or_else(|| panic!("{why}: stamped"));
        assert!(made.abs_diff(stamp) <= 1, "{why}: stamped on the output tick ({stamp} against {made})");
        assert_eq!((chest_units(&hg, out, &iron), chest_units(&hg, fuel, &leaf)), (1, 0), "{why}: one ingot, the twenty taken");
    }
}

/// S5 plan, "Joiners and the fuel chest": a local seat's chest window, driven as S4's local Shelf test drives
/// it, stays open across a machine draw; the frame writes no stale copy of the chest back over the draw, and
/// the remaining fuel is taken out through the window. Bag, live chest and burning unit after the next frame.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_local_seat_with_the_fuel_chest_open_loses_no_click_and_writes_back_no_stale_chest() {
    use crate::container_window::ContainerClick;
    use crate::handover_game::TestHudClick;
    let leaf = crate::item::Item::Block(block::OAK_LEAVES);
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("bloomery-window-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        let at = (cell[0], cell[1], cell[2]);
        let fuel = (at.0, at.1 + 1, at.2);
        stocked_bloomery_in(&mut hg.state.world, cell, leaves_stack(10));
        hg.state.players[0].open_chest = Some(fuel);
        hg.frames(1);
        let mut drawn = false;
        for _ in 0..8 {
            hg.logical_ticks(1);
            if chest_units(&hg, fuel, &leaf) < 10 {
                drawn = true;
                break;
            }
        }
        assert!(drawn, "{why}: the machine drew with the window open");
        assert_eq!(chest_units(&hg, fuel, &leaf), 9);
        hg.frames(1);
        assert_eq!(chest_units(&hg, fuel, &leaf), 9, "{why}: the open window wrote no stale chest back");
        assert_eq!(hg.state.players[0].open_chest, Some(fuel), "{why}: the window stays open");
        hg.state.test_hud_click = Some(TestHudClick::Chest(ContainerClick::Withdraw { slot: 0, all: true }));
        hg.frames(2);
        let held: u32 = hg.state.players[0].inventory.slots_iter().flatten().filter(|s| s.item == leaf).map(|s| u32::from(s.count)).sum();
        let left = chest_units(&hg, fuel, &leaf);
        let (burn, timer) = bloomery_burn(&hg, at);
        assert_eq!(left, 0, "{why}: the remaining fuel came out through the window");
        assert!(held >= 8, "{why}: into the bag ({held})");
        assert_eq!(20 * (10 - held - left), timer + burn, "{why}: every leaf not in the bag was drawn and is burnt or burning");
    }
}

// ── Tier 3 S5 step E3c — the Site Board's ask rows and the Bloomery's label through the real game ─────

/// Every text the last frame painted: its words, where (points) and the rectangle that clips it.
fn painted(hg: &HeadlessGame) -> Vec<(String, egui::Rect, egui::Rect)> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()), clip)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    hg.state.renderer.egui.last_shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut out));
    out
}

/// Where `words` was painted wholly inside its clip (on screen, not scrolled away).
fn shown_at(hg: &HeadlessGame, words: &str) -> Option<egui::Rect> {
    painted(hg).into_iter().find(|(t, r, clip)| t == words && clip.contains_rect(*r)).map(|(_, r, _)| r)
}

/// Does any painted text contain `part`?
fn painted_contains(hg: &HeadlessGame, part: &str) -> bool {
    painted(hg).iter().any(|(t, _, _)| t.contains(part))
}

/// Is the tick box of the row painted with `words` checked? A checked egui checkbox paints its tick as a
/// path in the box left of its words; an unchecked one paints none.
fn row_ticked(hg: &HeadlessGame, words: &str) -> bool {
    let r = shown_at(hg, words).unwrap_or_else(|| panic!("the row \"{words}\" is shown"));
    fn walk(shape: &egui::Shape, r: egui::Rect, hit: &mut bool) {
        match shape {
            egui::Shape::Path(p) if !p.points.is_empty() => {
                let b = egui::Rect::from_points(&p.points);
                let row = (r.min.y - 3.0)..=(r.max.y + 3.0);
                if row.contains(&b.center().y) && b.max.x <= r.min.x && b.min.x >= r.min.x - 40.0 {
                    *hit = true;
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, r, hit)),
            _ => {}
        }
    }
    let mut hit = false;
    hg.state.renderer.egui.last_shapes.iter().for_each(|s| walk(&s.shape, r, &mut hit));
    hit
}

/// A press and release of the primary button at `at`, through the frame's real egui input.
fn click_point(hg: &mut HeadlessGame, at: egui::Pos2) {
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at)];
    hg.frames(1);
    for pressed in [true, false] {
        hg.state.renderer.egui.headless_events = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
        ];
        hg.frames(1);
    }
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerGone];
    hg.frames(2);
}

fn click_words(hg: &mut HeadlessGame, words: &str) {
    let r = shown_at(hg, words).unwrap_or_else(|| panic!("\"{words}\" is shown: {:?}", painted(hg).iter().map(|p| &p.0).collect::<Vec<_>>()));
    click_point(hg, r.center());
}

fn board_window(hg: &HeadlessGame) -> egui::Rect {
    hg.state.renderer.egui.ctx.memory(|m| m.area_rect(egui::Id::new(("site_board_window", 0)))).expect("the board window was shown")
}

/// Wheel over the board window until `words` is shown inside the scrolling body.
fn scroll_until_shown(hg: &mut HeadlessGame, words: &str) -> egui::Rect {
    for _ in 0..80 {
        if let Some(r) = shown_at(hg, words) {
            return r;
        }
        let at = board_window(hg).center();
        hg.state.renderer.egui.headless_events = vec![
            egui::Event::PointerMoved(at),
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -20.0), phase: egui::TouchPhase::Move, modifiers: Default::default() },
        ];
        hg.frames(2);
    }
    panic!("\"{words}\" never scrolled into view");
}

fn jobs(n: usize) -> crate::site_board::SiteBoard {
    let mut board = crate::site_board::SiteBoard::default();
    for job in crate::site_board::Job::ALL.iter().take(n) {
        crate::site_board::apply(&mut board, crate::site_board::Op::add(*job)).unwrap();
    }
    board
}

/// A Site Board at `cell` holding `n` jobs, in a village Place (at `key`) showing `asks` and `closed`.
fn board_in_place(w: &mut crate::world::World, cell: [i32; 3], n: usize, key: PlaceKey, asks: [u8; 3], closed: u16) {
    w.set_block(cell[0], cell[1], cell[2], block::SITE_BOARD);
    w.site_boards.insert((cell[0], cell[1], cell[2]), jobs(n));
    let mut place = Place::new(key, PlaceKind::Village, 1);
    place.asks = asks;
    place.closed_asks = closed;
    w.places.places.insert(key, place);
}

/// Seat 0 opens the board at `cell` with Use, its hand empty, and the window settles.
fn open_board(hg: &mut HeadlessGame, cell: [i32; 3]) {
    hold_nothing(hg);
    aim_block(hg, 0, cell);
    use_press(hg, 0);
    hg.frames(6);
    assert_eq!(hg.state.players[0].open_site_board, Some((cell[0], cell[1], cell[2])), "Use opened the board");
}

fn hold_nothing(hg: &mut HeadlessGame) {
    let p = &mut hg.state.players[0];
    p.inventory.set_slot(0, None);
    p.hotbar_slot = 0;
    p.offhand = None;
}

fn ask(id: u8) -> &'static str {
    crate::hearth_ui::ask_words(id).expect("an ask with words")
}

/// The smallest supported seat, 320 x 180 points: a game booted at 320 x 180 pixels, one seat.
fn boot_smallest(tag: &str) -> (HeadlessGame, [i32; 3]) {
    isolate_saves();
    let name = unique(tag);
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world_sized(&name, 320, 180, LocalRouting::Standalone);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 0;
    let feet = clear_pad(&mut hg, None);
    let seat = seat_bounds(&hg, 0);
    assert_eq!((seat.width(), seat.height()), (320.0, 180.0), "a 320 x 180 point seat");
    (hg, feet)
}

const SIX_ROWS: ([u8; 3], u16) = ([4, 5, 6], (1 << 1) | (1 << 2) | (1 << 3));

/// S5 plan: a full board of eight jobs under three current and three closed ask rows on a 320 by 180
/// point seat. A click on an ask row asks for nothing; scrolled to the eighth job, a click toggles it at
/// its own index (7); Done closes the window. The world has no pace, so nothing recounts.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_click_on_an_ask_row_makes_no_op_and_a_job_below_it_toggles_at_its_own_index() {
    let (mut hg, feet) = boot_smallest("board-click");
    let cell = [feet[0], feet[1], feet[2] - 2];
    let at = (cell[0], cell[1], cell[2]);
    board_in_place(&mut hg.state.world, cell, 8, key_of(cell), SIX_ROWS.0, SIX_ROWS.1);
    let before = hg.state.world.site_boards[&at].clone();
    open_board(&mut hg, cell);
    let seat = seat_bounds(&hg, 0);
    assert!(seat.expand(1.0).contains_rect(board_window(&hg)), "the window stays inside the seat");

    let first = ask(4);
    assert!(!row_ticked(&hg, first), "a current ask is unticked");
    click_words(&mut hg, first);
    assert_eq!(hg.state.world.site_boards[&at], before, "a click on an ask row changes nothing");
    assert_eq!(hg.state.players[0].open_site_board, Some(at), "and the window stays open");
    let closed = scroll_until_shown(&mut hg, ask(1));
    assert!(row_ticked(&hg, ask(1)), "a closed ask is ticked");
    click_point(&mut hg, closed.center());
    assert_eq!(hg.state.world.site_boards[&at], before, "a click on a ticked ask row changes nothing");

    let eighth = crate::site_board::Job::ALL[7].label();
    scroll_until_shown(&mut hg, eighth);
    click_words(&mut hg, eighth);
    let mut want = before.clone();
    want.tasks[7].done = true;
    assert_eq!(hg.state.world.site_boards[&at], want, "the eighth job toggled, at index 7, and nothing else");
    assert!(seat.expand(1.0).contains_rect(board_window(&hg)), "still inside the seat");
    click_words(&mut hg, "Done");
    assert_eq!(hg.state.players[0].open_site_board, None, "Done closed it");
}

/// S5 plan: seven jobs and six ask rows on the smallest seat. The picker is opened, its last job chosen,
/// the eighth job is then on the board and shown, and Done closes the window.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_job_added_from_the_open_picker_on_the_smallest_seat() {
    use crate::site_board::Job;
    let (mut hg, feet) = boot_smallest("board-picker");
    let cell = [feet[0], feet[1], feet[2] - 2];
    let at = (cell[0], cell[1], cell[2]);
    board_in_place(&mut hg.state.world, cell, 7, key_of(cell), SIX_ROWS.0, SIX_ROWS.1);
    open_board(&mut hg, cell);
    scroll_until_shown(&mut hg, crate::site_board_ui::ADD_JOB);
    click_words(&mut hg, crate::site_board_ui::ADD_JOB);
    hg.frames(8);
    let last = Job::ALL[Job::ALL.len() - 1];
    scroll_until_shown(&mut hg, last.label());
    click_words(&mut hg, last.label());
    let tasks = &hg.state.world.site_boards[&at].tasks;
    assert_eq!(tasks.len(), 8, "the picker's last job was added");
    assert_eq!(tasks[7].job, last, "as the eighth job");
    hg.frames(2);
    assert!(scroll_until_shown(&mut hg, last.label()).is_finite(), "and the eighth job is shown");
    assert!(seat_bounds(&hg, 0).expand(1.0).contains_rect(board_window(&hg)), "inside the seat");
    click_words(&mut hg, "Done");
    assert_eq!(hg.state.players[0].open_site_board, None, "Done closed it");
}

/// A joined seat on a dedicated server whose world has no pace, with a Site Board at `cell` holding `n`
/// jobs in both worlds, and the Places `places` (key, asks, ticks) on the authority. Steps until the board's
/// jobs and every Place have reached the client.
fn joined_board(
    tag: &str,
    mode: crate::action_identity::InventoryMode,
    n: usize,
    cell_of: impl Fn([i32; 3], &HeadlessGame) -> [i32; 3],
) -> (HeadlessGame, crate::hosted_server::HostedServer, usize, [i32; 3]) {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode(&format!("{tag}-{mode:?}").to_lowercase(), mode);
    let feet = clear_pad(&mut hg, Some(&mut server));
    server.server.world.pace = 0;
    hg.state.world.pace = 0;
    let cell = cell_of(feet, &hg);
    server.server.world.set_block(cell[0], cell[1], cell[2], block::SITE_BOARD);
    server.server.world.site_boards.insert((cell[0], cell[1], cell[2]), jobs(n));
    hg.state.world.set_block(cell[0], cell[1], cell[2], block::SITE_BOARD);
    (hg, server, slot, cell)
}

fn put_place(server: &mut crate::hosted_server::HostedServer, key: PlaceKey, asks: [u8; 3], closed: u16) {
    let mut place = Place::new(key, PlaceKind::Village, 1);
    place.asks = asks;
    place.closed_asks = closed;
    server.server.world.places.places.insert(key, place);
}

/// Step until the client holds the board's jobs as the authority has them and the Place at `key`.
fn until_told(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, cell: [i32; 3], keys: &[PlaceKey]) {
    let at = (cell[0], cell[1], cell[2]);
    for _ in 0..200 {
        let jobs_there = hg.state.world.site_boards.get(&at).map(|b| &b.tasks) == server.server.world.site_boards.get(&at).map(|b| &b.tasks);
        let places_there = keys.iter().all(|k| {
            let want = crate::places_wire::view_of(&server.server.world.places.places[k], false);
            hg.state.remote_client.as_ref().and_then(|rc| rc.remote_places().view(*k)).map(|(_, v)| (v.asks, v.closed_asks)) == Some((want.asks, want.closed_asks))
        });
        if jobs_there && places_there {
            return;
        }
        harness_step(server, hg);
    }
    panic!("the board and the Places never reached the client");
}

fn sent_nothing(hg: &HeadlessGame) -> bool {
    hg.state.joiner_actions.len() == 0 && hg.state.remote_client.as_ref().is_some_and(|rc| rc.action_journal.as_ref().map_or(0, |j| j.len()) == 0)
}

/// S5 plan: the real board window of a joined Mirror seat, not a hand-built request. A click on an ask row
/// sends nothing; a click on the third job below the rows asks the authority, which toggles that job at its
/// own index, and the updated block view comes back. So the read-only flag is Strict's alone.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_mirror_joiners_click_on_a_job_below_the_ask_rows_toggles_it_on_the_authority() {
    use crate::action_identity::InventoryMode;
    let (mut hg, mut server, _slot, cell) = joined_board("board-mirror", InventoryMode::Mirror, 3, |feet, _| [feet[0], feet[1], feet[2] - 2]);
    let key = key_of(cell);
    put_place(&mut server, key, [4, 5, 6], 1 << 1);
    until_told(&mut hg, &mut server, cell, &[key]);
    let at = (cell[0], cell[1], cell[2]);
    let before = server.server.world.site_boards[&at].clone();
    open_board(&mut hg, cell);
    for id in [4, 5, 6, 1] {
        assert!(shown_at(&hg, ask(id)).is_some(), "the row for ask {id} is drawn");
    }
    assert!(row_ticked(&hg, ask(1)) && !row_ticked(&hg, ask(4)), "the closed ask ticked, the current one not");
    click_words(&mut hg, ask(5));
    harness_step(&mut server, &mut hg);
    assert!(sent_nothing(&hg), "a click on an ask row sends nothing");
    let third = before.tasks[2].job.label();
    click_words(&mut hg, third);
    assert_eq!(hg.state.joiner_actions.len(), 1, "the click on the job asked the authority");
    settle(&mut server, &mut hg);
    let mut want = before.clone();
    want.tasks[2].done = true;
    assert_eq!(server.server.world.site_boards[&at], want, "the authority toggled the job at index 2 and nothing else");
    assert_eq!(hg.state.world.site_boards[&at], want, "and the block view came back");
    assert_eq!(hg.state.players[0].open_site_board, Some(at), "the window stays open");
    assert!(joined_and_connected(&hg), "the session stays");
}

/// S5 decision 9: the real board window of a joined Strict seat that stands across a Place edge from the
/// board. The rows are the board's Place's (not the seat's); with asks and no player jobs it shows the asks,
/// not the empty line and not "Anyone can tick one off"; its picker does not open and nothing is sent. With
/// eight jobs it does not show "Take a job off to add another", and a click on a job sends nothing. The
/// session stays.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_modal_seat_does_not_drop_on_its_controllers_down_press() {
    let (mut hg, [x, y, z]) = boot("dispenser-no-drop", LocalRouting::Standalone);
    add_seat_1(&mut hg);
    hg.state.gamepad = crate::gamepad::GamepadSystem::offline_for_test();
    let _ = pad(&mut hg);
    let cell = [x + 2, y, z - 2];
    hg.state.world.set_block(cell[0], cell[1], cell[2], block::DISPENSER);
    aim_block(&mut hg, 1, cell);
    use_press(&mut hg, 1);
    assert_eq!(hg.state.players[1].open_dispenser, Some((cell[0], cell[1], cell[2])));
    hold(&mut hg, 1, ItemStack::new_block(block::COBBLESTONE, 4));
    hg.state.gamepad.button_for_test(0, gilrs::Button::DPadDown, true);
    hg.frames(1);
    assert_eq!(held_count(&hg, 1), Some(4));
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_chest_controller_opens_transfers_and_closes_on_its_own_seat() {
    let (mut hg, [x, y, z]) = boot("chest-controller", LocalRouting::Standalone);
    add_seat_1(&mut hg);
    hg.state.gamepad = crate::gamepad::GamepadSystem::offline_for_test();
    let _ = pad(&mut hg);
    let cell = [x + 2, y, z - 2];
    let key = (cell[0], cell[1], cell[2]);
    hg.state.world.set_block(key.0, key.1, key.2, block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, 7));
    hg.state.world.insert_chest(key, chest);
    aim_block(&mut hg, 1, cell);
    use_press(&mut hg, 1);
    hg.frames(5);
    assert_eq!(hg.state.players[1].open_chest, Some(key));
    assert!(hg.state.players[0].open_chest.is_none());

    hg.state.gamepad.press_a_for_test(0);
    hg.frames(1);
    hg.state.gamepad.release_a_for_test(0);
    hg.frames(1);
    assert!(hg.state.world.chest_at(key).unwrap().slots[0].is_none());
    assert_eq!(held_count(&hg, 1), Some(7));
    assert!(held_count(&hg, 0).is_none());
    hg.state.gamepad.press_b_for_test(0);
    hg.frames(1);
    assert!(hg.state.players[1].open_chest.is_none());
    assert!(!hg.state.players[1].crafting_ui.open);
    assert_eq!(held_count(&hg, 1), Some(7));
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_the_site_board_owns_its_controllers_scroll_and_back() {
    let (mut hg, [x, y, z]) = boot("board-controller", LocalRouting::Standalone);
    let board = [x, y, z - 2];
    board_in_place(&mut hg.state.world, board, 8, key_of(board), [0; 3], 0);
    open_board(&mut hg, board);
    add_seat_1(&mut hg);
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad = crate::gamepad::GamepadSystem::offline_for_test();
    hg.state.gamepad.pad_for_test(0);
    hg.state.gamepad.pad_for_test(1);
    hold(&mut hg, 0, ItemStack::new_block(block::COBBLESTONE, 4));

    hg.state.gamepad.button_for_test(0, gilrs::Button::DPadDown, true);
    hg.frames(1);
    assert_eq!(held_count(&hg, 0), Some(4), "scrolling cannot drop a block");

    let cell = (board[0], board[1], board[2]);
    hg.state.gamepad.button_for_test(0, gilrs::Button::DPadDown, false);
    hg.state.gamepad.button_for_test(0, gilrs::Button::North, true);
    hg.frames(1);
    hg.state.gamepad.button_for_test(0, gilrs::Button::North, false);
    hg.frames(24);
    hg.state.gamepad.press_a_for_test(1);
    hg.frames(1);
    assert!(hg.state.world.site_boards[&cell].tasks.iter().all(|task| !task.done));
    hg.state.gamepad.release_a_for_test(1);
    hg.state.gamepad.press_a_for_test(0);
    hg.frames(1);
    let tasks = &hg.state.world.site_boards[&cell].tasks;
    assert!(tasks[0].done, "the board's controller ticks its selected job");
    assert!(tasks[1..].iter().all(|task| !task.done));
    hg.state.gamepad.release_a_for_test(0);

    hg.state.gamepad.press_b_for_test(1);
    hg.frames(1);
    assert!(hg.state.players[0].open_site_board.is_some(), "another seat cannot close the board");
    hg.state.gamepad.press_b_for_test(0);
    hg.frames(1);
    assert!(hg.state.players[0].open_site_board.is_none());
    assert!(!hg.state.players[0].crafting_ui.open, "one Back press closes just the board");
    assert_eq!(held_count(&hg, 0), Some(4));
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_strict_seats_board_is_read_only_and_its_session_stays() {
    use crate::action_identity::InventoryMode;
    // A board within reach whose chunk column is not the seat's.
    let across = |feet: [i32; 3], hg: &HeadlessGame| {
        let eye = hg.state.players[0].player.eye_pos();
        let col = |c: [i32; 3]| (c[0].div_euclid(16), c[2].div_euclid(16));
        (1..=3)
            .flat_map(|d| [(-d, 0), (d, 0), (0, -d), (0, d)])
            .map(|(dx, dz)| [feet[0] + dx, feet[1], feet[2] + dz])
            .find(|&c| col(c) != col(feet) && crate::container_window::container_in_reach(eye, c))
            .unwrap_or_else(|| panic!("no reachable cell in another chunk column near {feet:?}"))
    };
    let (mut hg, mut server, _slot, cell) = joined_board("board-strict", InventoryMode::Strict, 0, across);
    let p = hg.state.players[0].player.pos;
    let (sx, sz) = ((p.x.floor() as i32).div_euclid(16), (p.z.floor() as i32).div_euclid(16));
    let (bx, bz) = (cell[0].div_euclid(16), cell[2].div_euclid(16));
    // A holds the board's column and not the seat's; B the seat's and not the board's.
    let (a, b) = if bx != sx {
        let d = sx - bx;
        (PlaceKey::new(bx - 4 * d, bz), PlaceKey::new(sx + 4 * d, sz))
    } else {
        let d = sz - bz;
        (PlaceKey::new(bx, bz - 4 * d), PlaceKey::new(sx, sz + 4 * d))
    };
    assert!(a.contains_column(bx, bz) && !a.contains_column(sx, sz) && b.contains_column(sx, sz) && !b.contains_column(bx, bz));
    put_place(&mut server, a, [4, 5, 6], 1 << 1);
    put_place(&mut server, b, [7, 8, 9], 0);
    until_told(&mut hg, &mut server, cell, &[a, b]);
    assert!(hg.state.strict_window_connection(), "a Strict seat");
    open_board(&mut hg, cell);
    for id in [4, 5, 6, 1] {
        assert!(shown_at(&hg, ask(id)).is_some(), "the board's Place's ask {id} is drawn");
    }
    for id in [7, 8, 9] {
        assert!(shown_at(&hg, ask(id)).is_none(), "the seat's Place's ask {id} is not");
    }
    assert!(!painted_contains(&hg, "Pick the jobs your crew is on"), "no help line inviting a pick (review m9)");
    assert!(!painted_contains(&hg, "Anyone can tick one off"), "no \"Anyone can tick one off\"");
    assert!(!painted_contains(&hg, crate::site_board_ui::EMPTY_LINE), "asks and no jobs: not the empty line");
    click_words(&mut hg, crate::site_board_ui::ADD_JOB);
    hg.frames(6);
    assert!(shown_at(&hg, crate::site_board::Job::ALL[0].label()).is_none(), "the picker does not open");
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(sent_nothing(&hg), "nothing is sent");

    // Eight jobs on the authority's board.
    let at = (cell[0], cell[1], cell[2]);
    server.server.world.site_boards.insert(at, jobs(8));
    until_told(&mut hg, &mut server, cell, &[a, b]);
    hg.frames(4);
    assert!(!painted_contains(&hg, "Take a job off to add another"), "a full board: no \"Take a job off to add another\"");
    assert!(!painted_contains(&hg, "Pick the jobs your crew is on"), "a full board: no help line either");
    assert!(shown_at(&hg, crate::site_board_ui::FULL_HEAD).is_some() || painted_contains(&hg, crate::site_board_ui::FULL_HEAD), "it says the board is full");
    let first = crate::site_board::Job::ALL[0].label();
    click_words(&mut hg, first);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(sent_nothing(&hg), "a click on a job sends nothing");
    assert_eq!(server.server.world.site_boards[&at], jobs(8), "the authority's board is unchanged");
    assert_eq!(hg.state.players[0].open_site_board, Some(at), "the window stays open");
    assert!(joined_and_connected(&hg), "the session stays");
}

/// S5 plan: a joined board window left open through two real recounts on the authority. A quiet Place shows
/// ask 2 ("Open ground"); a Commons Stone closes it at the next recount, and the one after clears the tick:
/// the row reads unticked, then ticked, then is gone, with the window never reopened and its jobs unchanged.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_board_left_open_follows_an_ask_through_two_recounts() {
    use crate::action_identity::InventoryMode;
    let (mut hg, mut server, _slot, cell) = joined_board("board-recounts", InventoryMode::Mirror, 2, |feet, _| [feet[0] - 2, feet[1], feet[2] - 1]);
    let feet = [cell[0] + 2, cell[1], cell[2] + 1];
    server.server.world.pace = 2;
    hg.state.world.pace = 2;
    server.server.set_play_mode(PlayMode::Survival);
    let hearth = (feet[0] + 2, feet[1], feet[2] - 1);
    crate::test_integration::places::place_hearth(&mut server.server.world, hearth, &crate::authorship::AuthorKey::Local(0)).expect("the host founds a Place");
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    let key = key_of([hearth.0, hearth.1, hearth.2]);
    assert!(key.contains_column(cell[0].div_euclid(16), cell[2].div_euclid(16)), "the board is in the Place");
    let place = |server: &crate::hosted_server::HostedServer| server.server.world.places.places[&key].clone();
    let step_until = |hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, cap: u32, what: &str, done: &dyn Fn(&crate::hosted_server::HostedServer) -> bool| {
        for _ in 0..cap {
            if done(server) {
                return;
            }
            harness_step(server, hg);
        }
        assert!(done(server), "{what}: not within {cap} steps");
    };
    let to_recount = |hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer| {
        let before = place(server).counted_tick;
        harness_step(server, hg);
        step_until(hg, server, 1_400, "a recount", &|s| s.server.world.places.places[&key].counted_tick != before);
        for _ in 0..2 * crate::places_wire::BEAT_TICKS {
            harness_step(server, hg);
        }
        hg.frames(2);
    };
    step_until(&mut hg, &mut server, 3_000, "Life known", &|s| s.server.world.places.places[&key].life_known);
    {
        let p = server.server.world.places.places.get_mut(&key).unwrap();
        p.life = 0;
        p.life_rem = 0;
    }
    to_recount(&mut hg, &mut server);
    assert!(place(&server).asks.contains(&2), "a quiet Place asks for open ground: {:?}", place(&server).asks);
    let at = (cell[0], cell[1], cell[2]);
    let board = server.server.world.site_boards[&at].clone();
    open_board(&mut hg, cell);
    let open_ground = ask(2);
    assert!(shown_at(&hg, open_ground).is_some() && !row_ticked(&hg, open_ground), "\"{open_ground}\" reads unticked");

    server.server.world.place_player_block(hearth.0 + 2, hearth.1, hearth.2, block::COMMONS_STONE);
    to_recount(&mut hg, &mut server);
    assert_eq!(place(&server).closed_asks & (1 << 2), 1 << 2, "closed at the recount");
    assert_eq!(hg.state.players[0].open_site_board, Some(at), "the window is still open");
    assert!(row_ticked(&hg, open_ground), "\"{open_ground}\" reads ticked");

    to_recount(&mut hg, &mut server);
    assert_eq!(place(&server).closed_asks & (1 << 2), 0, "the tick expired at the next recount");
    assert_eq!(hg.state.players[0].open_site_board, Some(at), "the window is still open");
    assert!(shown_at(&hg, open_ground).is_none(), "\"{open_ground}\" is gone");
    assert_eq!(hg.state.world.site_boards[&at], board, "the jobs are unchanged");
    assert_eq!(server.server.world.site_boards[&at], board);
}

/// A powered-or-not Bloomery at `cell` in `w`: a Lever two blocks east, facing west, driving it through a
/// cable.
fn cabled_bloomery_in(w: &mut crate::world::World, cell: [i32; 3], on: bool) {
    bloomery_in(w, cell);
    w.set_block(cell[0] + 1, cell[1], cell[2], block::CABLE);
    let lever = (cell[0] + 2, cell[1], cell[2]);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::West);
    dev.on = on;
    w.insert_power_device(lever, dev);
    // The power network recomputes where it is told something changed.
    w.notify_neighbours(lever);
}

/// S5 plan (decision 7): a local seat's rendered label for its Bloomery reads unpowered, the seat throws the
/// lever with Use, and the label reads powered; the fixed line is under it both times. Both routings.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_local_seats_bloomery_label_changes_when_its_power_is_switched() {
    use crate::power_ui::BLOOMERY_LINE;
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("bloomery-label-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0] - 1, feet[1], feet[2] - 3];
        cabled_bloomery_in(&mut hg.state.world, cell, false);
        hg.logical_ticks(4);
        hold_nothing(&mut hg);
        aim_block(&mut hg, 0, cell);
        hg.frames(3);
        assert!(shown_at(&hg, "Bloomery — unpowered").is_some(), "{why}: unpowered: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
        assert!(shown_at(&hg, BLOOMERY_LINE).is_some(), "{why}: the fixed line");
        let lever = [cell[0] + 2, cell[1], cell[2]];
        aim_block(&mut hg, 0, lever);
        use_press(&mut hg, 0);
        assert!(hg.state.world.power_device_at((lever[0], lever[1], lever[2])).is_some_and(|d| d.on), "{why}: Use threw the lever");
        hg.logical_ticks(4);
        aim_block(&mut hg, 0, cell);
        hg.frames(3);
        assert!(shown_at(&hg, "Bloomery — powered").is_some(), "{why}: powered: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
        assert!(shown_at(&hg, BLOOMERY_LINE).is_some(), "{why}: the fixed line still");
    }
}

/// S5 plan (decision 7): a joined seat aims at a Bloomery the authority is running (a lever drives it
/// through a cable, a Stone Mill feeds it, coal in the chest above): the rendered label is the name and the
/// fixed line, with no powered or unpowered wording, though the client's own world would read it powered.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_bloomery_hover_is_the_fixed_text_while_a_cable_powers_it() {
    use crate::action_identity::InventoryMode;
    use crate::power_ui::BLOOMERY_LINE;
    isolate_saves();
    let (mut hg, mut server, _slot) = joined_window_client_mode("bloomery-joined-label", InventoryMode::Mirror);
    let feet = clear_pad(&mut hg, Some(&mut server));
    server.server.simulates_block_machines = true;
    let cell = [feet[0] - 1, feet[1], feet[2] - 3];
    let at = (cell[0], cell[1], cell[2]);
    // On the authority: driven through a cable, an unpowered Stone Mill three blocks west, coal above, a
    // chest below.
    let w = &mut server.server.world;
    cabled_bloomery_in(w, cell, true);
    let mill = (cell[0] - 3, cell[1], cell[2]);
    w.set_block(mill.0, mill.1, mill.2, block::STONE_MILL);
    w.insert_power_device(mill, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, crate::meta::Facing::North));
    crate::places::works::follow_block(w, mill, block::AIR, block::STONE_MILL);
    let mut fuel = crate::chest::ChestData::new();
    fuel.slots[0] = Some(coal(4));
    w.set_block(cell[0], cell[1] + 1, cell[2], block::CHEST);
    w.insert_chest((cell[0], cell[1] + 1, cell[2]), fuel);
    w.set_block(cell[0], cell[1] - 1, cell[2], block::CHEST);
    w.insert_chest((cell[0], cell[1] - 1, cell[2]), crate::chest::ChestData::new());
    // The client's world holds the same blocks and also a lever thrown on beside the machine (a joined
    // client runs no power sweep, so its cable is never energised): its own world reads the machine powered.
    cabled_bloomery_in(&mut hg.state.world, cell, true);
    let beside = (cell[0] - 1, cell[1], cell[2]);
    hg.state.world.set_block(beside.0, beside.1, beside.2, block::LEVER);
    let mut on = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::North);
    on.on = true;
    hg.state.world.insert_power_device(beside, on);
    assert!(crate::power::is_block_powered(&hg.state.world, at), "the client's world would read it powered");
    let mut producing = false;
    for _ in 0..40 {
        harness_step(&mut server, &mut hg);
        if server.server.world.places.machines.get(&at).is_some_and(|m| m.timer > 0) {
            producing = true;
            break;
        }
    }
    let w = &server.server.world;
    assert!(
        producing,
        "the authority is producing iron (its timer runs): powered {}, cable {}, record {:?}, device {:?}, fuel {:?}, machines {}",
        crate::power::is_block_powered(w, at),
        w.get_block(cell[0] + 1, cell[1], cell[2]),
        w.places.machines.get(&at),
        w.power_device_at(at).map(|d| (d.kind, d.fuel.as_ref().map(|f| f.fuel_ticks_remaining))),
        w.chest_at((cell[0], cell[1] + 1, cell[2])).map(|c| c.slots[0].clone()),
        server.server.simulates_block_machines,
    );
    assert!(crate::power::is_block_powered(&server.server.world, at), "the cable powers it on the authority");
    hold_nothing(&mut hg);
    aim_block(&mut hg, 0, cell);
    hg.frames(3);
    let texts: Vec<String> = painted(&hg).into_iter().map(|p| p.0).collect();
    assert!(shown_at(&hg, "Bloomery").is_some(), "the name: {texts:?}");
    assert!(shown_at(&hg, BLOOMERY_LINE).is_some(), "the fixed line: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains("powered")), "no powered or unpowered wording: {texts:?}");
    assert!(joined_and_connected(&hg));
}

/// S5 plan: aimed at the Bloomery's top face with coal in the main hand and a chest in the off-hand. A local
/// seat (both routings) and a Mirror seat place the chest and keep the coal, so the Bloomery does not take
/// the held item; a Strict seat keeps both and the cell stays empty, by its main-hand rule.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_an_off_hand_chest_goes_onto_a_bloomery_while_the_main_hand_holds_coal() {
    use crate::action_identity::InventoryMode;
    let chests = |n| ItemStack::new_block(block::CHEST, n);
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("bloomery-offhand-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        bloomery_in(&mut hg.state.world, cell);
        let top = [cell[0], cell[1] + 1, cell[2]];
        hold(&mut hg, 0, coal(2));
        hg.state.players[0].offhand = Some(chests(2));
        aim_floor(&mut hg, 0, top);
        use_press(&mut hg, 0);
        hg.frames(2);
        assert_eq!(block_at(&hg, top), block::CHEST, "{why}: the chest is on top");
        assert_eq!(hg.state.players[0].offhand, Some(chests(1)), "{why}: from the off-hand");
        assert_eq!(held_count(&hg, 0), Some(2), "{why}: the coal stays");
    }
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let why = format!("{mode:?}");
        let (mut hg, mut server, slot, cell) = joined_bloomery("bloomery-offhand", mode);
        let top = [cell[0], cell[1] + 1, cell[2]];
        hold_joined(&mut hg, &mut server, slot, coal(2));
        hg.state.players[0].offhand = Some(chests(2));
        server.server.players[slot].offhand = Some(chests(2));
        aim_floor(&mut hg, 0, top);
        use_press(&mut hg, 0);
        settle(&mut server, &mut hg);
        let on_server = server.server.world.get_block(top[0], top[1], top[2]);
        let offhands = (hg.state.players[0].offhand.clone(), server.server.players[slot].offhand.clone());
        let coal_held = (hg.state.players[0].inventory.slot(0).cloned(), server.server.players[slot].inventory.slot(0).cloned());
        if mode == InventoryMode::Mirror {
            assert_eq!(on_server, block::CHEST, "{why}: the chest is on top on the authority");
            assert_eq!(offhands, (Some(chests(1)), Some(chests(1))), "{why}: one chest from the off-hand on both copies");
        } else {
            assert_eq!(on_server, block::AIR, "{why}: the cell stays empty");
            assert_eq!(offhands, (Some(chests(2)), Some(chests(2))), "{why}: both chests kept on both copies");
        }
        assert_eq!(coal_held, (Some(coal(2)), Some(coal(2))), "{why}: the coal stays on both copies");
        assert!(joined_and_connected(&hg), "{why}: the session stays");
    }
}

// ── Review of the S5 diff, M1 — the order of the Places step and the machine step, pinned ─────────────

/// Pinned, not changed (T §15, "the order of the Places step and the machine step"): the standalone client
/// runs the Places step before the machine step in its tick, and a dedicated server runs the machine step
/// first. So a first ingot that lands exactly on a recount tick is counted by that recount on a dedicated
/// server (Iron capacity 3 at once), and on the standalone client only by the next recount, 1,200 ticks
/// later (capacity 0, then 3). The fixture is the same on both: a Place with its body present, a powered
/// Bloomery fed by a Stone Mill, its 20 leaves put in 400 ticks before a recount.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_first_ingot_on_a_recount_tick_counts_at_once_on_dedicated_and_one_recount_later_standalone() {
    use crate::places::state::Rung;
    let iron = Rung::Iron.index();
    // The dedicated server's order: the machine step, then the Places step.
    assert_eq!(crate::test_integration::bloomery_village::dedicated_first_ingot_on_a_recount_tick(), (3, 3), "dedicated: 3 at once");
    // The standalone client's order: the Places step, then the machine step.
    let (mut hg, feet) = boot("m1-order", LocalRouting::Standalone);
    let b = [feet[0] - 3, feet[1], feet[2] + 2];
    let at = (b[0], b[1], b[2]);
    stocked_bloomery_in(&mut hg.state.world, b, leaves_stack(20));
    hg.state.world.chest_at_mut((at.0, at.1 + 1, at.2)).expect("the fuel chest").slots[0] = None;
    let hearth = [feet[0], feet[1], feet[2] - 3];
    hold(&mut hg, 0, hearth_stack(1));
    place_hearth_by_click(&mut hg, 0, hearth);
    let key = key_of(hearth);
    assert!(place_of(&hg, hearth).is_some(), "a Place was founded");
    assert!(key.contains_column(b[0].div_euclid(16), b[2].div_euclid(16)), "the Bloomery is in the Place");
    let counted = |hg: &HeadlessGame| hg.state.world.places.places[&key].counted_tick;
    let mut first = None;
    for _ in 0..200 {
        hg.logical_ticks(1);
        if let Some(t) = counted(&hg) {
            first = Some(t);
            break;
        }
    }
    let r = first.expect("the Place's first recount");
    let until = |hg: &mut HeadlessGame, tick: u64| {
        while hg.state.tick_counter < tick {
            hg.logical_ticks(1);
        }
        assert_eq!(hg.state.tick_counter, tick);
    };
    until(&mut hg, r + 800);
    assert_eq!(counted(&hg), Some(r), "no recount since");
    hg.state.world.chest_at_mut((at.0, at.1 + 1, at.2)).expect("the fuel chest").slots[0] = Some(leaves_stack(20));
    until(&mut hg, r + 1_200);
    let stamp = hg.state.world.places.machines[&at].last_output_tick;
    assert_eq!((stamp, counted(&hg)), (Some(r + 1_200), Some(r + 1_200)), "standalone: the first ingot on a recount tick");
    assert_eq!(hg.state.world.places.places[&key].capacity[iron], 0, "standalone: that recount ran before the ingot, so 0");
    until(&mut hg, r + 2_400);
    assert_eq!(counted(&hg), Some(r + 2_400), "the next recount");
    assert_eq!(hg.state.world.places.places[&key].capacity[iron], 3, "standalone: 3 one recount later");
}

// ── Review of the S5 diff, M4 — a real joined client fuels a Bloomery through its own chest window ────

/// Units of `item` in the joined seat's own view of the container it has open (its mirror).
fn mirror_units(hg: &HeadlessGame, item: &crate::item::Item) -> Option<u32> {
    let mirror = hg.state.players[0].shared_container.as_ref()?;
    match &mirror.contents {
        crate::container_window::ContainerData::Chest(c) => {
            Some(c.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum())
        }
        crate::container_window::ContainerData::Furnace(_) => None,
    }
}

/// The joined seat asks to open the chest at `cell` (with a right-click through its real use arm when
/// `click`, else through the open request that arm makes, `request_shared_open`, for a chest the seat's
/// ray cannot reach past the block above it), and steps until its own window is open on the server's
/// answer.
fn open_joined_chest(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, cell: [i32; 3], click: bool) {
    if click {
        aim_block(hg, 0, cell);
        use_press(hg, 0);
    } else {
        hg.state.request_shared_open(0, cell);
    }
    for _ in 0..20 {
        harness_step(server, hg);
        if hg.state.players[0].open_chest == Some((cell[0], cell[1], cell[2])) && hg.state.players[0].shared_container.is_some() {
            return;
        }
    }
    panic!("the joined chest window never opened on {cell:?}");
}

/// Review of the S5 diff, M4: a real joined Mirror client (its own `GameState` and `RemoteClient` on a real
/// dedicated server) opens the chest above a powered, fed Bloomery through its real use arm, puts twenty
/// leaves in it through its own chest window (the window's click, as the local window test drives it), and
/// then sees, in its own view of that chest, the count fall as the authority's machine draws, one leaf a
/// step; with the window closed and the chest below opened the same way, its own view holds the ingot.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_mirror_client_fuels_a_bloomery_through_its_own_chest_window_and_sees_it_draw() {
    use crate::container_window::ContainerClick;
    use crate::handover_game::TestHudClick;
    let leaf = crate::item::Item::Block(block::OAK_LEAVES);
    let iron = crate::item::Item::Material(MaterialId::IronIngot);
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode("bloomery-joined-fuel", crate::action_identity::InventoryMode::Mirror);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let b = [feet[0], feet[1], feet[2] - 2];
    let (fuel, out) = ([b[0], b[1] + 1, b[2]], [b[0], b[1] - 1, b[2]]);
    stocked_bloomery_in(&mut server.server.world, b, leaves_stack(1));
    server.server.world.chest_at_mut((fuel[0], fuel[1], fuel[2])).expect("the fuel chest").slots[0] = None;
    for (c, id) in [(b, block::BLOOMERY), (fuel, block::CHEST), (out, block::CHEST)] {
        hg.state.world.set_block(c[0], c[1], c[2], id);
    }
    // Twenty leaves in bag slot 9 on both copies of the window; the hand holds nothing.
    let p = &mut hg.state.players[0];
    p.hotbar_slot = 0;
    p.inventory.set_slot(0, None);
    p.inventory.set_slot(9, Some(leaves_stack(20)));
    server.server.players[slot].inventory.set_slot(0, None);
    server.server.players[slot].inventory.set_slot(9, Some(leaves_stack(20)));
    open_joined_chest(&mut hg, &mut server, fuel, true);
    assert_eq!(mirror_units(&hg, &leaf), Some(0), "its view of the fuel chest is empty");
    hg.state.test_hud_click = Some(TestHudClick::Chest(ContainerClick::Deposit { slot: 9, all: true }));
    harness_step(&mut server, &mut hg);
    assert!(hg.state.players[0].inventory.slot(9).is_none(), "the leaves left its own bag");
    // Its own view follows the authority's chest as the machine draws, one leaf every twenty ticks: it
    // shows every count from 20 down to 0, in order (second review of the S5 diff, 6). Sampled every tick.
    let mut seen = vec![mirror_units(&hg, &leaf).expect("the window is open")];
    let on_server = |server: &crate::hosted_server::HostedServer| {
        server.server.world.chest_at((fuel[0], fuel[1], fuel[2])).map_or(0, |c| c.slots.iter().flatten().filter(|s| s.item == leaf).map(|s| u32::from(s.count)).sum::<u32>())
    };
    let mut agreed_at_15 = false;
    for _ in 0..620 {
        harness_step(&mut server, &mut hg);
        let mine = mirror_units(&hg, &leaf).expect("the window stays open");
        if seen.last() != Some(&mine) {
            seen.push(mine);
            if mine == 15 {
                assert_eq!(on_server(&server), 15, "its view agrees with the authority's chest");
                agreed_at_15 = true;
            }
        }
    }
    assert_eq!(seen, (0..=20).rev().collect::<Vec<u32>>(), "its view of the chest counts down by one, every count seen, as the machine draws");
    assert!(agreed_at_15, "the agreement was checked");
    assert!(server.server.players[slot].inventory.slot(9).is_none(), "the server's copy of the bag gave them");
    assert_eq!(on_server(&server), 0, "all twenty drawn on the authority");
    // Look in the chest below through the same window.
    hg.state.players[0].open_chest = None;
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.players[0].shared_container.is_none(), "the window closed");
    open_joined_chest(&mut hg, &mut server, out, false);
    assert_eq!(mirror_units(&hg, &iron), Some(1), "the ingot below, in its own view");
    assert!(joined_and_connected(&hg), "the session stays");
}

// ── Tier 3 S8a — the Gas Works through the client's own executions ──────────────────────────────────

/// A powered Gas Works at `cell` (its Lever latched east of it) with `fuel` in a chest above it.
fn stocked_gas_works_in(w: &mut crate::world::World, cell: [i32; 3], fuel: Option<ItemStack>) {
    let at = (cell[0], cell[1], cell[2]);
    w.set_block(at.0, at.1, at.2, block::GAS_WORKS);
    w.insert_power_device(at, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::GasWorks, crate::meta::Facing::North));
    crate::places::works::follow_block(w, at, block::AIR, block::GAS_WORKS);
    let lever = (at.0 + 1, at.1, at.2);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = fuel;
    w.set_block(at.0, at.1 + 1, at.2, block::CHEST);
    w.insert_chest((at.0, at.1 + 1, at.2), chest);
}

/// The Gas Works's burn time left, timer and stamp.
fn gas_works_state(hg: &HeadlessGame, at: (i32, i32, i32)) -> (u32, u32, Option<u64>) {
    let burn = hg.state.world.power_device_at(at).and_then(|d| d.fuel.as_ref()).map_or(0, |f| f.fuel_ticks_remaining);
    let m = &hg.state.world.places.machines[&at];
    (burn, m.timer, m.last_output_tick)
}

/// The third execution: the client's own, standalone (`GameState::tick` runs the machine phase) and
/// `--solo-hosted` (the local authority borrows the world at the early machine boundary). Nine planks: the
/// charge 1,996 ticks after the first draw (one phase a step), once, 160 burn ticks left; then it rests.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_gas_works_charges_once_per_cycle_through_the_client_in_both_routings() {
    let plank = crate::item::Item::Block(block::OAK_PLANKS);
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("gas-works-cycle-{routing:?}").to_lowercase(), routing);
        let cell = [feet[0], feet[1], feet[2] - 3];
        let at = (cell[0], cell[1], cell[2]);
        let fuel = (at.0, at.1 + 1, at.2);
        stocked_gas_works_in(&mut hg.state.world, cell, Some(ItemStack::new_block(block::OAK_PLANKS, 9)));
        let mut first = None;
        for _ in 0..8 {
            hg.logical_ticks(1);
            if chest_units(&hg, fuel, &plank) < 9 {
                first = Some(hg.state.tick_counter);
                break;
            }
        }
        let t1 = first.unwrap_or_else(|| panic!("{why}: the first draw within two steps"));
        assert_eq!(gas_works_state(&hg, at), (236, 4, None), "{why}: one plank, four burn ticks");
        let mut charged = None;
        for _ in 0..2_100 {
            hg.logical_ticks(1);
            if gas_works_state(&hg, at).2.is_some() {
                charged = Some(hg.state.tick_counter);
                break;
            }
        }
        let charged = charged.unwrap_or_else(|| panic!("{why}: a charge"));
        assert_eq!(charged, t1 + 1_996, "{why}: 1,996 ticks after the first draw");
        let stamp = gas_works_state(&hg, at).2.unwrap();
        assert!(charged.abs_diff(stamp) <= 1, "{why}: stamped on the charge tick ({stamp} against {charged})");
        assert_eq!((chest_units(&hg, fuel, &plank), gas_works_state(&hg, at)), (0, (160, 0, Some(stamp))), "{why}: nine planks, 160 left");
        hg.logical_ticks(400);
        assert_eq!(gas_works_state(&hg, at), (160, 0, Some(stamp)), "{why}: resting");
        // The second cycle (S8a diff review, 3): nine more planks while it rests; it charges again at age 13,996.
        hg.state.world.chest_at_mut(fuel).expect("the fuel chest").slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, 9));
        let mut again = None;
        for _ in 0..14_000 {
            hg.logical_ticks(1);
            if gas_works_state(&hg, at).2 != Some(stamp) {
                again = gas_works_state(&hg, at).2;
                break;
            }
        }
        let again = again.unwrap_or_else(|| panic!("{why}: a second charge"));
        assert_eq!(again, stamp + 12_000 + 1_996, "{why}: the second charge at age 13,996");
        let (burn, timer, _) = gas_works_state(&hg, at);
        assert_eq!((timer, burn + 240 * chest_units(&hg, fuel, &plank)), (0, 160 + 9 * 240 - 2_000), "{why}: the second 2,000 burn ticks");
    }
}

/// When a charge lands on a recount tick, each local execution counts it on its own order (S8a diff review, 3):
/// standalone (and the web build, which runs the same client tick) recounts the Places BEFORE the machine phase,
/// so that recount still reads Air 0 and the charge first counts at the following recount; `--solo-hosted` runs
/// the machine at the authority's early boundary and the Places later in its window, so the same recount reads
/// Air 3. Seat 0 stands in a founded Place; the Gas Works inside it is unpowered with its timer at 1,999 and coal
/// burning, its Lever thrown just before the step tick, and the Place's recount made due on that step.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_charge_on_a_recount_tick_counts_on_each_executions_order() {
    use crate::places::state::Rung;
    let air = Rung::Air.index();
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("gas-works-recount-{routing:?}").to_lowercase(), routing);
        let hearth = [feet[0], feet[1], feet[2] - 3];
        hold(&mut hg, 0, hearth_stack(1));
        place_hearth_by_click(&mut hg, 0, hearth);
        let key = key_of(hearth);
        assert!(place_of(&hg, hearth).is_some(), "{why}: a Place was founded");
        let cell = [feet[0] + 2, feet[1], feet[2] - 2];
        let at = (cell[0], cell[1], cell[2]);
        stocked_gas_works_in(&mut hg.state.world, cell, None);
        let lever = (at.0 + 1, at.1, at.2);
        hg.state.world.power_device_at_mut(lever).expect("the Lever").on = false;
        {
            let w = &mut hg.state.world;
            w.places.machines.get_mut(&at).expect("its record").timer = crate::places::works::GAS_WORKS_PERIOD - 1;
            w.power_device_at_mut(at).expect("its device").fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: 4_800, ..Default::default() });
        }
        // Two ticks before a step tick (no machine beat falls between: beats are every 4 ticks, steps every 20).
        while hg.state.tick_counter % 20 != 18 {
            hg.logical_ticks(1);
        }
        assert_eq!(gas_works_state(&hg, at).2, None, "{why}: unpowered, no charge yet");
        hg.state.world.power_device_at_mut(lever).expect("the Lever").on = true;
        hg.state.world.places.places.get_mut(&key).expect("the Place").counted_tick = None;
        let mut on = None;
        for _ in 0..3 {
            hg.logical_ticks(1);
            if let Some(s) = gas_works_state(&hg, at).2 {
                on = Some(s);
                break;
            }
        }
        let s = on.unwrap_or_else(|| panic!("{why}: the charge on the step tick"));
        let p = place_of(&hg, hearth).expect("the Place");
        assert_eq!(p.counted_tick, Some(s), "{why}: the recount and the charge fell on one tick");
        let want = if routing == LocalRouting::Standalone { 0 } else { 3 };
        assert_eq!(p.capacity[air], want, "{why}: the recount on the charge tick reads Air {want}");
        // The following recount counts it on both.
        let recount = s + crate::places::step::RECOUNT_TICKS;
        while hg.state.tick_counter < recount + 20 {
            hg.logical_ticks(1);
        }
        let p = place_of(&hg, hearth).expect("the Place");
        assert!(p.counted_tick.is_some_and(|t| t >= recount), "{why}: recounted again");
        assert_eq!(p.capacity[air], 3, "{why}: the following recount counts the charge");
    }
}

/// The chain on the client's tick: a powered Sawmill standing on the Gas Works's fuel chest fells a
/// three-log oak (twelve planks) into it, and the Gas Works burns them to its first charge. Both routings.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_sawmill_chain_fuels_a_gas_works_to_its_first_charge() {
    let plank = crate::item::Item::Block(block::OAK_PLANKS);
    for routing in both_routings() {
        let why = format!("{routing:?}");
        let (mut hg, feet) = boot(&format!("gas-works-chain-{routing:?}").to_lowercase(), routing);
        let y = feet[1];
        let gw = [feet[0], y - 2, feet[2] - 3];
        let at = (gw[0], gw[1], gw[2]);
        let fuel = (at.0, at.1 + 1, at.2);
        let saw = (at.0, y, at.2);
        let w = &mut hg.state.world;
        stocked_gas_works_in(w, gw, None);
        w.set_block(saw.0, saw.1, saw.2, block::SAWMILL);
        w.insert_power_device(saw, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, crate::meta::Facing::North));
        crate::places::works::follow_block(w, saw, block::AIR, block::SAWMILL);
        let lever = (saw.0 + 1, saw.1, saw.2);
        w.set_block(lever.0, lever.1, lever.2, block::LEVER);
        let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::North);
        dev.on = true;
        w.insert_power_device(lever, dev);
        for i in 0..4 {
            w.set_block(saw.0 - 3 + i, y, saw.2 - 4, block::SAPLING_OAK);
        }
        w.set_block(saw.0 - 2, y - 1, saw.2, block::DIRT);
        for i in 0..3 {
            w.set_block(saw.0 - 2, y + i, saw.2, block::OAK_LOG);
        }
        w.places.machines.get_mut(&saw).expect("the Sawmill's record").timer = crate::places::works::SAWMILL_PERIOD - crate::sim_clock::MACHINE_BEAT as u32;
        let mut stocked = false;
        for _ in 0..8 {
            hg.logical_ticks(1);
            if chest_units(&hg, fuel, &plank) + gas_works_state(&hg, at).0 / 240 >= 11 {
                stocked = true;
                break;
            }
        }
        assert!(stocked, "{why}: the Sawmill felled the oak into the fuel chest");
        let mut charged = false;
        for _ in 0..2_100 {
            hg.logical_ticks(1);
            if gas_works_state(&hg, at).2.is_some() {
                charged = true;
                break;
            }
        }
        assert!(charged, "{why}: the planks burnt to the first charge");
        let (burn, timer, _) = gas_works_state(&hg, at);
        assert_eq!((timer, chest_units(&hg, fuel, &plank) * 240 + burn), (0, 12 * 240 - 2_000), "{why}: twelve planks, 2,000 burnt");
    }
}
