//! Tier 3 S9-10 — the owed GPU harness tests for the Raise (S9-7), the Work Plaque (S9-8) and joined play (S9-9),
//! through the REAL game: the click and hold arms, the windows drawn and clicked through egui, and for a joiner a real
//! `RemoteClient` on a real dedicated `HostedServer`.
//!
//! Setup shortcuts, as in `works.rs`: the site is carved and the Town's numbers are set by hand, and a Work's row is
//! put at the step a test needs (`works::testing`, `WorkTable::grow`) instead of being built for hours. The sign-in is
//! a thread binding (`persona_bound::bound_as`). Not here: the Lighthouse's beam (no beam renderer exists).
use super::plaque_window::{click_words, shown_at};
use super::*;
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::ItemStack;
use crate::local_routing::LocalRouting;
use crate::places::state::{Cell, PlaceKey, RungState, Stage, FULL};
use crate::play_mode::PlayMode;
use crate::works::state::{Setter, Thanks, WorkKey, SIZE_FULL};
use crate::works::testing::{self, person};
use crate::works_wire::WorkTarget;
use glam::Vec3;

pub(super) fn aim(hg: &mut HeadlessGame, seat: usize, at: Vec3) {
    let d = (at - hg.state.players[seat].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[seat].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

pub(super) fn centre(c: Cell) -> Vec3 {
    Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5, c.2 as f32 + 0.5)
}

/// Keep the Town a Town in `w` (the Places step recounts it as play goes on).
pub(super) fn pin_town(w: &mut crate::world::World, key: PlaceKey) {
    let p = w.places.places.get_mut(&key).expect("the Town stands");
    for r in &mut p.rungs {
        *r = RungState { progress: FULL, plentiful: true };
    }
    p.life = 800;
    p.life_known = true;
    p.was_alive = true;
    assert_eq!(p.stage(), Stage::Town);
}

/// A local game on `routing`: a flat, clear site 20 above sea level round seat 0, a Town round it (seat 0 its
/// founder), and the Foundation Stone at the site's centre. Seat 0 stands three blocks south of the stone.
pub(super) fn local_site(tag: &str, routing: LocalRouting) -> (HeadlessGame, Cell, PlaceKey) {
    isolate_saves();
    let name = format!("{tag}-{routing:?}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-").to_lowercase();
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
    let (stone, key) = town_site(&mut hg, (8, 0));
    hg.state.world.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 + 3.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    hg.frames(2);
    (hg, stone, key)
}

/// The site of [`local_site`] in the world `hg` is playing, with its Town and no stone: the Hearth `hearth` columns
/// (x, z) from the site's centre. Returns the stone's cell and the Place.
pub(super) fn town_site(hg: &mut HeadlessGame, hearth: (i32, i32)) -> (Cell, PlaceKey) {
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let p = hg.state.players[0].player.pos;
    let base = crate::biome::SEA_LEVEL + 20;
    let stone = (p.x.floor() as i32, base, p.z.floor() as i32);
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            hg.state.world.set_block(x, base - 1, z, block::STONE);
            for y in base..crate::world::WORLD_HEIGHT {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    let hearth = (stone.0 + hearth.0, base, stone.2 + hearth.1);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    hg.state.world.places.found_hearth(key, Some(AuthorKey::Local(0)), hearth, 0).expect("founded");
    pin_town(&mut hg.state.world, key);
    (stone, key)
}

/// The Lighthouse at `stone` in `key`'s Place of `w`, in its Raise step from `tick`: one Person Keystone (the home
/// credit) and three villager hands set, `ready` hands ready; the lamp room's plinth laid.
fn put_at_raise(w: &mut crate::world::World, key: PlaceKey, stone: Cell, tick: u64, ready: u8) -> usize {
    let mut row = testing::chosen(key, stone);
    row.incarnation = w.places.places[&key].incarnation;
    row.stage = 3;
    row.step = 1;
    row.step_started_tick = tick;
    row.sockets = vec![(0, Setter::Person(WorkKey::Home)), (1, Setter::Hand), (2, Setter::Hand), (3, Setter::Hand)];
    row.hands_used_keystones = 3;
    row.hands_ready = ready;
    let at = w.works.pick(row).expect("the row fits");
    let lamp = lamp_cell(w, at);
    w.set_block(lamp.0, lamp.1 - 1, lamp.2, block::COBBLESTONE);
    w.set_block(lamp.0, lamp.1, lamp.2, block::AIR);
    at
}

fn lamp_cell(w: &crate::world::World, at: usize) -> Cell {
    let r = w.works.get(at).expect("the row");
    let def = crate::works::def::work(r.id).expect("the Lighthouse");
    (r.stone.0 + i32::from(def.lamp[0]), r.stone.1 + i32::from(def.lamp[1]), r.stone.2 + i32::from(def.lamp[2]))
}

/// Hold seat 0's Use (and, with `seat_one`, seat 1's controller Use) for `ticks` logical ticks, one frame a tick
/// with no wall-clock tick inside it, the way the session runs them (a lent world's server ticks too).
fn hold_use(hg: &mut HeadlessGame, seat_one: bool, ticks: u32) {
    hg.state.players[0].place_cooldown = 0;
    hg.state.input.cursor_captured = true;
    hg.state.input.right_held = true;
    if seat_one {
        hg.state.gamepad.pad_for_test(0).left_trigger = 1.0;
    }
    for _ in 0..ticks {
        hg.state.tick_accumulator = web_time::Duration::ZERO;
        hg.state.last_tick = web_time::Instant::now();
        hg.frames(1);
        hg.logical_ticks(1);
    }
    hg.state.input.right_held = false;
    if seat_one {
        hg.state.gamepad.pad_for_test(0).left_trigger = 0.0;
    }
    hg.frames(1);
}

pub(super) fn work_row(w: &crate::world::World, stone: Cell) -> crate::works::state::SavedWork {
    w.works.get(w.works.at_stone(stone).expect("the Work")).expect("the row").clone()
}

// ── S9-7: the Raise ──────────────────────────────────────────────────

/// S9-7 — a lone seat raises the lesser Lighthouse by holding Use on the stone, standalone and on a lending
/// (`--solo-hosted`) host: the hold is taken through the real hold arm, the works beat raises it (one Person
/// Keystone and three hands: the lesser Work), the lamp and the Work Plaque stand, and the plaque window opens for
/// the seat on raising day.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seat_raises_the_lesser_lighthouse_alone() {
    for routing in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        let _signed_out = crate::persona_bound::bound_as(1, None);
        let (mut hg, stone, key) = local_site("raise-alone", routing);
        let tick = hg.state.tick_counter;
        let at = put_at_raise(&mut hg.state.world, key, stone, tick, 3);
        let lamp = lamp_cell(&hg.state.world, at);
        aim(&mut hg, 0, centre(stone));
        pin_town(&mut hg.state.world, key);
        hold_use(&mut hg, false, 45);
        let row = work_row(&hg.state.world, stone);
        assert!(!row.under_way(), "{routing:?}: raised by the seat's hold");
        assert_eq!(row.size, crate::works::raise::SIZE_LESSER, "{routing:?}: one person and three hands: the lesser Work");
        assert_eq!(hg.state.world.get_block(lamp.0, lamp.1, lamp.2), crate::works::raise::LAMP_BLOCK, "{routing:?}: the lamp");
        let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
        assert_eq!(hg.state.world.get_block(plaque.0, plaque.1, plaque.2), block::WORK_PLAQUE, "{routing:?}: the plaque");
        hg.frames(2);
        let win = hg.state.players[0].open_work_plaque.as_ref().unwrap_or_else(|| panic!("{routing:?}: the plaque window opened"));
        assert!(win.raising_day && win.plaque == plaque, "{routing:?}: on raising day, at the plaque");
        assert!(hg.state.players[0].open_work_stone.is_none(), "{routing:?}: a hold opened no stone window");
    }
}

/// S9-7 — two sofa seats, both signed out, are two people: with one villager hand ready their two holds and the hand
/// are three of four and the Work waits; with a second hand ready it is raised, and full.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_two_sofa_seats_raise_a_full_lighthouse() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, key) = local_site("raise-couch", LocalRouting::Standalone);
    hg.state.world.places.places.get_mut(&key).unwrap().members.insert(
        AuthorKey::Local(1),
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() },
    );
    assert_eq!(hg.state.add_local_seat(Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 - 2.5)), 1);
    hg.state.gamepad.pad_for_test(0);
    hg.frames(2);
    let tick = hg.state.tick_counter;
    let at = put_at_raise(&mut hg.state.world, key, stone, tick, 1);
    assert!(hg.state.world.works.grow(at, |r| {
        r.sockets[1].1 = Setter::Person(WorkKey::Seat(1));
        r.hands_used_keystones = 2;
    }));
    aim(&mut hg, 0, centre(stone));
    aim(&mut hg, 1, centre(stone));
    pin_town(&mut hg.state.world, key);
    hold_use(&mut hg, true, 25);
    let held = crate::works::raise::view(&hg.state.world, at, hg.state.tick_counter, &hg.state.works_seat_bodies()).map(|v| v.holding);
    assert_eq!(held, Some(2), "two signed-out seats are two people");
    assert!(work_row(&hg.state.world, stone).under_way(), "two people and one hand: the Work waits");

    assert!(hg.state.world.works.grow(at, |r| r.hands_ready = 2));
    aim(&mut hg, 0, centre(stone));
    aim(&mut hg, 1, centre(stone));
    pin_town(&mut hg.state.world, key);
    hold_use(&mut hg, true, 45);
    let row = work_row(&hg.state.world, stone);
    assert!(!row.under_way(), "raised with the second hand");
    assert_eq!(row.size, SIZE_FULL, "two people and half the hands: full");
}

// ── S9-8: the Work Plaque at local seats ─────────────────────────────

/// A raised Lighthouse at the site (the home credit on its deed list with a thanks from `person(2)` waiting, no
/// Ribbon hung; `person(1)` listed), its plaque standing; seat 0 one block south of the plaque, facing it.
pub(super) fn local_raised(tag: &str) -> (HeadlessGame, Cell, Cell, PlaceKey) {
    let (mut hg, stone, key) = local_site(tag, LocalRouting::Standalone);
    let mut row = testing::raised(key, stone);
    row.incarnation = hg.state.world.places.places[&key].incarnation;
    row.ribbons.clear();
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    hg.state.world.works.pick(row).expect("the row fits");
    hg.state.world.set_block(plaque.0, plaque.1, plaque.2, block::WORK_PLAQUE);
    hg.state.players[0].player.pos = Vec3::new(plaque.0 as f32 + 0.5, stone.1 as f32, plaque.2 as f32 + 2.5);
    hg.frames(2);
    (hg, stone, plaque, key)
}

fn open_plaque_at_seat_0(hg: &mut HeadlessGame, plaque: Cell) {
    aim(hg, 0, centre(plaque));
    right_click(hg);
    hg.frames(2);
    assert!(hg.state.players[0].open_work_plaque.is_some(), "Use opened the plaque window");
    assert!(!hg.state.players[0].open_work_plaque.as_ref().unwrap().raising_day);
}

/// S9-8 — Use on the Work Plaque opens its window, drawn with the Work's deed lines; the drawn "Give thanks"
/// button, clicked through egui, leaves the home credit's thanks to the one person it may thank, and the window
/// says so; a second thanks is not offered.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_work_plaque_lists_deeds_and_takes_a_thanks() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque, _) = local_raised("plaque-thanks");
    open_plaque_at_seat_0(&mut hg, plaque);
    let at = hg.state.world.works.at_stone(stone).unwrap();
    let body = crate::works::plaque::view_body(&hg.state.world, at, Some(&WorkKey::Home), crate::works::names::Route::Local).expect("the body");
    assert!(!body.lines.is_empty(), "deed lines");
    for line in &body.lines {
        assert!(shown_at(&hg, line).is_some(), "the deed line {line:?} is drawn");
    }
    let offer = body.offer.expect("the home credit may thank");
    assert_eq!(offer.to.len(), 1, "one person to thank");
    let to = offer.to[0].0.clone();
    assert!(shown_at(&hg, "Give thanks").is_some());
    click_words(&mut hg, "Give thanks", 0);
    let row = work_row(&hg.state.world, stone);
    let mine: Vec<&Thanks> = row.thanks.iter().filter(|t| t.from == WorkKey::Home).collect();
    assert_eq!(mine.len(), 1, "one thanks from the home credit");
    assert_eq!(mine[0].to, to, "to the one offered");
    hg.frames(2);
    assert!(shown_at(&hg, crate::works_plaque_game::THANKED_NOTE).is_some(), "the window says so");
    assert!(shown_at(&hg, "Give thanks").is_none(), "no second thanks is offered");
}

/// S9-8 — "Hang a ribbon" on the plaque arms seat 0 and closes the window; its next Use, aimed at the top of a
/// floor block, hangs the Ribbon in the empty cell above it.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_ribbon_is_hung_from_the_plaque() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque, _) = local_raised("plaque-ribbon");
    open_plaque_at_seat_0(&mut hg, plaque);
    assert!(shown_at(&hg, "Someone left you thanks").is_some());
    click_words(&mut hg, "Hang a ribbon", 0);
    assert!(hg.state.players[0].armed_ribbon.is_some(), "armed");
    assert!(hg.state.players[0].open_work_plaque.is_none(), "the window closed");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::works_plaque_game::ARMED_TOAST));
    let spot = (plaque.0 + 2, stone.1, plaque.2 + 1);
    aim(&mut hg, 0, Vec3::new(spot.0 as f32 + 0.5, spot.1 as f32 - 0.02, spot.2 as f32 + 0.5));
    right_click(&mut hg);
    hg.frames(1);
    assert_eq!(hg.state.world.get_block(spot.0, spot.1, spot.2), block::RIBBON, "hung above the floor");
    assert_eq!(work_row(&hg.state.world, stone).ribbons, vec![(spot, person(2))], "the thanks' giver's Ribbon");
    assert!(hg.state.players[0].armed_ribbon.is_none());
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::works_plaque_game::HUNG_TOAST));
}

/// S9-8 (S9-9 carry-in item 5) — two seats: seat 0 armed with a Ribbon; seat 1 opening a Cornerstone window with its
/// controller leaves seat 0's arm alone; seat 0's next Use, at the sky, puts the Ribbon away.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_another_seats_window_keeps_the_arm_and_the_sky_puts_it_away() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque, key) = local_raised("plaque-arm-two");
    hg.state.world.places.places.get_mut(&key).unwrap().members.insert(
        AuthorKey::Local(1),
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() },
    );
    assert_eq!(hg.state.add_local_seat(Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 - 2.5)), 1);
    hg.state.gamepad.pad_for_test(0);
    hg.frames(2);
    open_plaque_at_seat_0(&mut hg, plaque);
    click_words(&mut hg, "Hang a ribbon", 0);
    assert!(hg.state.players[0].armed_ribbon.is_some(), "seat 0 armed");

    aim(&mut hg, 1, centre(stone));
    hg.state.players[1].place_cooldown = 0;
    hg.state.gamepad.pad_for_test(0).left_trigger = 1.0;
    hg.frames(1);
    hg.state.gamepad.pad_for_test(0).left_trigger = 0.0;
    hg.frames(2);
    assert!(hg.state.players[1].open_work_stone.is_some(), "seat 1's Cornerstone window is open");
    assert!(hg.state.players[0].armed_ribbon.is_some(), "seat 0's arm survives another seat's window");

    hg.state.players[0].camera.pitch = 1.5;
    right_click(&mut hg);
    hg.frames(1);
    assert!(hg.state.players[0].armed_ribbon.is_none(), "the Use at the sky dropped the arm");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::works_plaque_game::PUT_AWAY_TOAST));
    assert!(work_row(&hg.state.world, stone).ribbons.is_empty(), "nothing hung");
}

// ── S9-9: joined ─────────────────────────────────────────────────────

/// `id` at `c` in both the joined client's world and its server's.
pub(super) fn both(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, c: Cell, id: block::BlockId) {
    hg.state.world.set_block(c.0, c.1, c.2, id);
    server.server.world.set_block(c.0, c.1, c.2, id);
}

/// A joined seat on a dedicated server, its verified key `[key; 32]`, on a clear pad; the Foundation Stone two
/// blocks north of its feet in both worlds. Returns the game, the server, the joiner's slot and the stone.
pub(super) fn joined_site(tag: &str, key: u8) -> (HeadlessGame, crate::hosted_server::HostedServer, usize, Cell) {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client(tag);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let stone = (feet[0], feet[1], feet[2] - 2);
    both(&mut hg, &mut server, stone, block::WORK_STONE);
    server.server.players[slot].verified_pubkey = Some([key; 32]);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    (hg, server, slot, stone)
}

/// S9-9 — a joiner lays a footing cell by hand (the server counts it for the joiner's verified key), and when the
/// Work is in its Raise step holds Use on the stone: the client's hold arm (`refresh_joined_hold`) asks the server,
/// the joiner's hand and three villager hands raise it at the server's beat, and the joined client opens the plaque
/// window for the seat on raising day (`refresh_joined_plaques`, the joined auto-open).
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joiner_lays_a_cell_and_joins_the_raise() {
    const KEY: u8 = 0x5B;
    let (mut hg, mut server, slot, stone) = joined_site("works-joined-raise", KEY);
    // A Place round the stone on the server (its Hearth three blocks east of the feet), and the Lighthouse chosen.
    let hearth = (stone.0 + 3, stone.1, stone.2 + 2);
    both(&mut hg, &mut server, hearth, block::HEARTH);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    let w = &mut server.server.world;
    w.pace = 2; // the works phase runs only in a world with a pace
    w.places.found_hearth(key, Some(AuthorKey::Npub(testing::npub(9))), hearth, 0).expect("founded");
    pin_town(w, key);
    let mut row = testing::chosen(key, stone);
    row.incarnation = w.places.places[&key].incarnation;
    let at = w.works.pick(row).expect("the row fits");
    crate::works::build::reindex(w); // as the real Pick does: the Build cells are indexed

    // One footing cell (stage cell (7, 0, 11): one east and five south of the stone) laid by the joiner's click.
    let cell = (stone.0 + 1, stone.1, stone.2 + 5);
    let def = crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap();
    let cells = crate::works::build::build_cells(def, server.server.world.works.get(at).unwrap()).unwrap().2;
    assert!(cells.contains(&(cell, block::COBBLESTONE)), "a footing Build cell");
    let cob = ItemStack::new_block(block::COBBLESTONE, 4);
    hg.state.players[0].hotbar_slot = 0;
    hg.state.players[0].inventory.set_slot(0, Some(cob.clone()));
    server.server.players[slot].hotbar_slot = 0;
    server.server.players[slot].inventory.set_slot(0, Some(cob));
    for _ in 0..2 {
        harness_step(&mut server, &mut hg);
    }
    aim(&mut hg, 0, Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 - 0.05, cell.2 as f32 + 0.5));
    right_click(&mut hg);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    assert_eq!(server.server.world.get_block(cell.0, cell.1, cell.2), block::COBBLESTONE, "laid on the server");
    let joiner = WorkKey::Npub(testing::npub(KEY));
    assert_eq!(work_row(&server.server.world, stone).laid, vec![(joiner, vec![cell])], "counted for the joiner's key");

    // The Work at its Raise step (one Person Keystone, three hands set, three ready), the lamp's plinth laid.
    let t = server.server.tick_counter;
    let lamp = lamp_cell(&server.server.world, at);
    assert!(server.server.world.works.grow(at, |r| {
        r.stage = 3;
        r.step = 1;
        r.step_started_tick = t;
        r.laid.clear();
        r.sockets = vec![(0, Setter::Person(WorkKey::Home)), (1, Setter::Hand), (2, Setter::Hand), (3, Setter::Hand)];
        r.hands_used_keystones = 3;
        r.hands_ready = 3;
    }));
    server.server.world.set_block(lamp.0, lamp.1 - 1, lamp.2, block::COBBLESTONE);
    server.server.world.set_block(lamp.0, lamp.1, lamp.2, block::AIR);
    for _ in 0..30 {
        pin_town(&mut server.server.world, key);
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.joined_raising_at([stone.0, stone.1, stone.2]), "the joined client's Places say Raising");

    // Hold Use on the stone: the hold arm asks the server; the beat raises the Work.
    aim(&mut hg, 0, centre(stone));
    let _ = hold_right_click(&mut hg, Some(&mut server), 20, 45);
    let row = work_row(&server.server.world, stone);
    let wr = crate::works::holder::WorkRef { place: row.place, incarnation: row.incarnation, id: row.id };
    assert!(
        !row.under_way(),
        "the joiner's hand and three villager hands raise it: target {:?}, sent {:?}, holds {}, wait {:?}, body {:?}",
        hg.state.players[0].target_block,
        hg.state.works_windows.joined_hold,
        server.server.world.works_holds.held_for(wr),
        server.server.world.works_holds.wait(wr),
        server.server.players[slot].player.pos,
    );
    assert_eq!(row.size, crate::works::raise::SIZE_LESSER);
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    assert_eq!(server.server.world.get_block(plaque.0, plaque.1, plaque.2), block::WORK_PLAQUE);
    assert!(hg.state.players[0].open_joined_work.is_none_or(|t| t != WorkTarget::Stone([stone.0, stone.1, stone.2])), "a hold opened no stone window");

    // The joined auto-open: the client sees the Work turn raised and opens the plaque window for its seat.
    let mut opened = None;
    for _ in 0..30 {
        harness_step(&mut server, &mut hg);
        if let Some(t) = hg.state.players[0].open_joined_work {
            opened = Some(t);
            break;
        }
    }
    assert_eq!(opened, Some(WorkTarget::Plaque([plaque.0, plaque.1, plaque.2])), "the plaque window opened on raising day");
}

/// S9-9 — a listed joiner at a raised Work's plaque: Use opens the joined window, drawn from the server's body; its
/// "Give thanks" leaves the joiner's thanks on the server; "Hang a ribbon" arms the seat and its next Use hangs the
/// Ribbon of the thanks waiting for it on the server.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joiner_thanks_and_hangs_a_ribbon_at_the_plaque() {
    const GIVER: u8 = 1;
    const OTHER: u8 = 3;
    let (mut hg, mut server, _slot, stone) = joined_site("works-joined-plaque", GIVER);
    let place = PlaceKey::new(stone.0.div_euclid(16), stone.2.div_euclid(16));
    let mut row = testing::raised(place, stone);
    row.ribbons.clear();
    row.deeds.push((1, 1, person(OTHER)));
    row.thanks.push(Thanks { from: person(OTHER), to: person(GIVER), part: 0, day: 5 });
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    server.server.world.works.pick(row).expect("the row fits");
    both(&mut hg, &mut server, plaque, block::WORK_PLAQUE);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }

    aim(&mut hg, 0, centre(plaque));
    right_click(&mut hg);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    assert_eq!(hg.state.players[0].open_joined_work, Some(WorkTarget::Plaque([plaque.0, plaque.1, plaque.2])));
    assert!(hg.state.remote_client.as_ref().unwrap().work_body().is_some(), "the server's body came");
    hg.frames(1);
    assert!(shown_at(&hg, "Give thanks").is_some(), "the joined window draws the plaque's offer");
    click_words(&mut hg, "Give thanks", 0);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    let r = work_row(&server.server.world, stone);
    assert_eq!(r.thanks.iter().filter(|t| t.from == person(GIVER)).map(|t| t.to.clone()).collect::<Vec<_>>(), vec![person(OTHER)], "thanked on the server");

    // The offer moves on; then "Hang a ribbon" and the next Use on the top of the floor beside the feet.
    for _ in 0..25 {
        harness_step(&mut server, &mut hg);
    }
    hg.frames(1);
    click_words(&mut hg, "Hang a ribbon", 0);
    assert!(hg.state.works_windows.joined_ribbon.is_some(), "armed");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::works_plaque_game::ARMED_TOAST));
    let feet = hg.state.players[0].player.pos;
    let spot = (feet.x.floor() as i32 + 1, feet.y.floor() as i32, feet.z.floor() as i32 + 1);
    aim(&mut hg, 0, Vec3::new(spot.0 as f32 + 0.5, spot.1 as f32 - 0.02, spot.2 as f32 + 0.5));
    right_click(&mut hg);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.works_windows.joined_ribbon.is_none(), "the arm is spent");
    assert_eq!(server.server.world.get_block(spot.0, spot.1, spot.2), block::RIBBON, "hung on the server");
    assert_eq!(work_row(&server.server.world, stone).ribbons, vec![(spot, person(OTHER))]);
}

/// S9 merge review (Codex minor 6) — a joiner thanks at the plaque and leaves the world (`GameState::leave_world`,
/// the real teardown) while the served thanks' body-bearing reply is in flight: the joined window and the client go
/// with the visit, the server's view ends with the slot, and the thanks stands.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_world_change_with_a_thanks_reply_in_flight_attaches_nothing() {
    const GIVER: u8 = 1;
    const OTHER: u8 = 3;
    let (mut hg, mut server, slot, stone) = joined_site("works-joined-leave", GIVER);
    let place = PlaceKey::new(stone.0.div_euclid(16), stone.2.div_euclid(16));
    let mut row = testing::raised(place, stone);
    row.ribbons.clear();
    row.deeds.push((1, 1, person(OTHER)));
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    server.server.world.works.pick(row).expect("the row fits");
    both(&mut hg, &mut server, plaque, block::WORK_PLAQUE);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    aim(&mut hg, 0, centre(plaque));
    right_click(&mut hg);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    hg.frames(1);
    click_words(&mut hg, "Give thanks", 0);
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    let offer = server.work_slot_for_test(slot).open().map(|o| o.offer).expect("the view is open");
    // The server alone runs on: the new body goes out under a new offer, unread by the client.
    for _ in 0..25 {
        server.tick();
    }
    assert!(server.work_slot_for_test(slot).open().is_some_and(|o| o.offer != offer), "a body-bearing reply in flight");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Abandon, crate::world_exit::ExitTo::Lobby), "left");
    assert!(hg.state.remote_client.is_none(), "the client went with the world");
    assert_eq!(hg.state.players.first().and_then(|p| p.open_joined_work), None, "no joined window");
    for _ in 0..5 {
        server.tick();
    }
    assert!(server.work_slot_for_test(slot).open().is_none(), "the server's view ended with the slot");
    let r = work_row(&server.server.world, stone);
    assert_eq!(r.thanks.iter().filter(|t| t.from == person(GIVER)).count(), 1, "the thanks stands");
}

/// S9-9 — the joined death screen: the authority's `DiedOf.kept_at_hearth` (`OwnLifeEvent::Died(_, Some(true))`)
/// draws "You kept everything you carried."; a death it says was not kept does not. The half before this (a real
/// halo death settled by the authority, its `DiedOf` sent and decoded into `Died(_, Some(true))` by a real client)
/// is driven without a GPU by `hosted_server::hearth_death_tests::a_joiner_dying_on_the_completion_beat_is_told_what_the_authority_decided`.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_death_kept_by_a_halo_says_so_on_the_death_screen() {
    use crate::remote_client::{build_join_request_guest, OwnLifeEvent, RemoteClient};
    for kept in [true, false] {
        isolate_saves();
        let name = format!("works-joined-death-{kept}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-").to_lowercase();
        let mut hg = HeadlessGame::boot_into_world(&name);
        hg.state.set_play_mode(PlayMode::Survival);
        let (_server_transport, client_transport) = crate::transport::channel_pair();
        let mut client = RemoteClient::from_transport(Box::new(client_transport), build_join_request_guest("Traveller", 0), None);
        client.pending_life_events.push(OwnLifeEvent::Died(crate::survival::DamageCause::Generic, Some(kept)));
        hg.state.remote_client = Some(client);
        hg.state.handover_test_network_receive();
        assert!(hg.state.players[0].combat.just_died, "{kept}");
        hg.logical_ticks(1);
        hg.frames(2);
        assert!(hg.state.players[0].combat.dead, "{kept}: the death screen is up");
        assert_eq!(hg.state.players[0].death_kept_at_hearth, Some(kept));
        assert_eq!(shown_at(&hg, crate::hearth_ui::DEATH_KEPT).is_some(), kept, "{kept}: the kept line");
    }
}
