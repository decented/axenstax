//! Tier 3 S9-7 — the Raise, the two sizes, raising day and the gift (plan §S9-7; Spec W §3.4 Raise, §3.5-§3.7).
//!
//! The Lighthouse at `STONE` (8, BASE, 8) in the Town at `PLACE` (seats 0 and 1 are its people); its Raise step is
//! stage 3, step 1, `hands` 4; its lamp is 34 above the stone and its plaque one above and four south.

use glam::Vec3;

use super::works_build::{alive, picked, row, A, B, BASE, C, PLACE, STONE};
use crate::block;
use crate::persona_bound;
use crate::places::state::{Cell, Halo, PlaceKey};
use crate::works::raise::{self, SeatBody, DEED_AT_RAISING, HOLD_LEASE, RAISE_SURGE, SIZE_LESSER};
use crate::works::state::{Setter, WorkKey, SIZE_FULL};
use crate::world::World;

const LAMP: Cell = (8, BASE + 34, 8);
const PLAQUE: Cell = (8, BASE + 1, 12);
/// The tick the Raise step began.
pub(crate) const T0: u64 = 10_000;
/// The Lighthouse's stone, for the joined Raise tests on the wire (S9-9 piece 2a).
pub(crate) const RAISE_STONE: Cell = STONE;

fn at(w: &World) -> usize {
    w.works.at_stone(STONE).expect("the Work")
}

fn person(k: [u8; 32]) -> WorkKey {
    WorkKey::Npub(crate::works::state::npub_of(&k))
}

/// The Lighthouse in its Raise step (stage 3, step 1, begun at `T0`), its four Keystones set by `setters`, with
/// `ready` villager hands and `used` hands spent in the Keystones step; the Town alive.
pub(crate) fn at_raise_with(setters: [Setter; 4], used: u8, ready: u8) -> World {
    let (mut w, _) = picked();
    alive(&mut w);
    let a = at(&w);
    assert!(w.works.grow(a, |r| {
        r.stage = 3;
        r.step = 1;
        r.step_started_tick = T0;
        r.sockets = setters.into_iter().enumerate().map(|(i, s)| (i as u8, s)).collect();
        r.hands_used_keystones = used;
        r.hands_ready = ready;
    }));
    // S9-9 carry-in — the lamp room's plinth (the raising waits for a lamp with nothing under it).
    w.set_block(LAMP.0, LAMP.1 - 1, LAMP.2, block::COBBLESTONE);
    w
}

/// A lone player's Lighthouse: one Person Keystone and three hands, three hands ready for the Raise.
fn at_raise() -> World {
    at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3)
}

/// The stone's centre: feet here are within reach.
const CENTRE: Vec3 = Vec3::new(STONE.0 as f32 + 0.5, STONE.1 as f32 + 0.5, STONE.2 as f32 + 0.5);

/// A body at the stone's centre plus `off`, alive.
fn body(seat: usize, off: Vec3) -> SeatBody {
    SeatBody { seat, feet: Vec3::new(STONE.0 as f32 + 0.5, STONE.1 as f32 + 0.5, STONE.2 as f32 + 0.5) + off, alive: true, joined: None }
}

fn hold(w: &mut World, seat: usize, tick: u64) -> bool {
    raise::hold_local(w, seat, STONE, CENTRE, tick, || None)
}

fn beat(w: &mut World, tick: u64, bodies: &[SeatBody]) -> Vec<Cell> {
    crate::works::phase::run_with(w, tick, bodies)
}

fn raised(w: &World) -> bool {
    !row(w).under_way()
}

// ── Holds ────────────────────────────────────────────────────────────

#[test]
fn a_hold_refreshed_200_ticks_ago_counts_and_201_does_not() {
    let beat_tick = T0 + 400;
    for (age, counts) in [(HOLD_LEASE, true), (HOLD_LEASE + 1, false)] {
        let mut w = at_raise();
        assert!(hold(&mut w, 0, beat_tick - age), "the hold is taken");
        beat(&mut w, beat_tick, &[body(0, Vec3::ZERO)]);
        assert_eq!(raised(&w), counts, "a hold {age} ticks old");
    }
}

#[test]
fn twelve_blocks_counts_and_twelve_point_zero_one_does_not() {
    for (d, counts) in [(12.0f32, true), (12.01, false)] {
        let mut w = at_raise();
        assert!(hold(&mut w, 0, T0 + 390));
        beat(&mut w, T0 + 400, &[body(0, Vec3::new(d, 0.0, 0.0))]);
        assert_eq!(raised(&w), counts, "feet {d} blocks off");
    }
}

#[test]
fn a_released_hold_counts_for_nothing() {
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    raise::release_local(&mut w, 0);
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "released");
    assert!(hold(&mut w, 0, T0 + 410), "held again");
    beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w), "held again, it counts");
}

#[test]
fn a_dead_body_or_one_missing_at_the_works_phase_does_not_count() {
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    let dead = SeatBody { alive: false, ..body(0, Vec3::ZERO) };
    beat(&mut w, T0 + 400, &[dead]);
    assert!(!raised(&w), "a dead body");
    beat(&mut w, T0 + 400, &[body(1, Vec3::ZERO)]);
    assert!(!raised(&w), "the holding seat has no body");
}

#[test]
fn a_sign_in_change_ends_seat_0s_hold() {
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    persona_bound::rebind(2, Some(A));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "the stamp it was taken under is gone");
}

#[test]
fn a_hold_needs_the_raise_step_and_belongs_to_it() {
    let mut w = at_raise();
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.step = 0), "the lamp room's Build step");
    assert!(!hold(&mut w, 0, T0 + 390), "no hold outside the Raise step");
    assert!(w.works.grow(a, |r| r.step = 1));
    assert!(hold(&mut w, 0, T0 + 390));
    // The step begins again (a later tick): the hold belonged to the step it was taken in.
    assert!(w.works.grow(a, |r| r.step_started_tick = T0 + 395));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "a hold of another step counts for nothing");
    assert_eq!(w.works_holds.held_for(crate::works::holder::WorkRef { place: PLACE, incarnation: row(&w).incarnation, id: 1 }), 0, "and is gone");
}

#[test]
fn home_and_its_bound_persona_hold_once() {
    // A raise of 4 with no hands ready: seat 0 signed in as the owner A (proven) binds the home credit, so seat 0
    // signed out (the home credit) is A still.
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 0);
    let owner = crate::works::state::npub_of(&A);
    assert!(raise::hold_local(&mut w, 0, STONE, CENTRE, T0 + 390, || Some(owner.clone())));
    assert_eq!(row(&w).home_as, Some(person(A)), "the owner's proven persona binds the home credit");
    // Seat 0 signed out now, and its earlier hold left standing (a hold is its seat's: the second takes its place).
    persona_bound::rebind(2, None);
    assert!(hold(&mut w, 0, T0 + 391));
    let bodies = [body(0, Vec3::ZERO)];
    assert_eq!(raise::view(&w, at(&w), T0 + 400, &bodies).map(|v| v.holding), Some(1), "one person holding");
    // Three hands ready make four with one person, never with the owner counted twice.
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.hands_ready = 2));
    beat(&mut w, T0 + 400, &bodies);
    assert!(!raised(&w), "one person and two hands are three of four");
}

#[test]
fn a_hand_accrued_in_the_same_beat_counts() {
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 2);
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.last_hand_day = 3));
    w.places.places.get_mut(&PLACE).unwrap().day_marked = 4;
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w), "the hand this beat accrued is the fourth");
    assert_eq!(row(&w).hands_used_raise, 3);
}

#[test]
fn the_raise_needs_one_real_holder() {
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3);
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.hands_ready = 4), "even with every hand ready");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "no holder, no raising");
}

#[test]
fn the_raise_beat_order_holds_before_the_works_phase_on_standalone_and_the_authority_reads_local_bodies() {
    let src = include_str!("../game_loop.rs");
    let at = |n: &str| src.find(n).unwrap_or_else(|| panic!("{n}"));
    assert!(at("self.refresh_raise_holds(&intents);") < at("crate::works::phase::run_with(&mut self.world, self.tick_counter, &bodies);"), "holds first");
    assert!(at("self.refresh_raise_holds(&intents);") < at("self.tick_hosted_server(tally_before);"), "and before the authority window");
    let server = include_str!("../server.rs");
    let w = server.find("crate::works::phase::run_with(&mut self.world, self.tick_counter, &bodies);").expect("the authority's call");
    // S9-9 piece 2a: the authority reads every body in the world (`works_bodies`), a joiner's with its connection's
    // attach generation (a joined hold is bound to that visit).
    assert!(server[..w].rfind("let bodies = self.works_bodies();").is_some_and(|b| w - b < 200), "the authority's bodies");
    let wb = server.find("pub fn works_bodies(&self)").expect("works_bodies");
    assert!(server[wb..wb + 800].contains("joined: sp.server_simulated.then_some(sp.attach_gen)"), "a joiner's body carries its visit");
    assert!(server[w..].find("self.pending_block_changes.push").is_some_and(|d| d < 400), "the raising's cells go out");
}

// ── Sizes ────────────────────────────────────────────────────────────

fn raised_size(setters: [Setter; 4], used: u8, ready: u8, holders: &[(usize, Option<[u8; 32]>)]) -> u8 {
    let mut w = at_raise_with(setters, used, ready);
    let mut bodies = Vec::new();
    for &(seat, persona) in holders {
        let _g = persona_bound::bound_as(1, persona);
        assert!(hold(&mut w, seat, T0 + 390), "seat {seat} holds");
        bodies.push(body(seat, Vec3::ZERO));
    }
    let _g = persona_bound::bound_as(1, holders.iter().find(|(s, _)| *s == 0).and_then(|(_, p)| *p));
    beat(&mut w, T0 + 400, &bodies);
    assert!(raised(&w), "raised");
    row(&w).size
}

#[test]
fn a_work_raised_alone_is_the_lesser_work() {
    let size = raised_size([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3, &[(0, None)]);
    assert_eq!(size, SIZE_LESSER);
}

#[test]
fn two_people_on_one_sofa_raise_a_full_work() {
    let size = raised_size([Setter::Person(WorkKey::Home), Setter::Person(WorkKey::Seat(1)), Setter::Hand, Setter::Hand], 2, 2, &[(0, None), (1, None)]);
    assert_eq!(size, SIZE_FULL, "seat 0 and seat 1 are two people");
    let alone = raised_size([Setter::Person(WorkKey::Seat(1)), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3, &[(1, None)]);
    assert_eq!(alone, SIZE_LESSER, "one sofa seat alone is one person");
}

#[test]
fn two_npubs_and_halves_of_hands_raise_a_full_work_and_three_of_four_hands_do_not() {
    let two = [Setter::Person(person(A)), Setter::Person(person(B)), Setter::Hand, Setter::Hand];
    let def = crate::works::def::work(1).unwrap();
    let mut w = at_raise_with(two.clone(), 2, 2);
    let a = at(&w);
    let r = w.works.get(a).unwrap().clone();
    assert_eq!(raise::size_of(def, &r, &[person(A)], 2, 4), SIZE_FULL, "two persons, half and half");
    assert_eq!(raise::size_of(def, &r, &[person(A)], 3, 4), SIZE_LESSER, "three of four Raise hands");
    let mut three = r.clone();
    three.hands_used_keystones = 3;
    assert_eq!(raise::size_of(def, &three, &[person(A)], 0, 4), SIZE_LESSER, "three of four Keystone hands");
    let mut washed = r.clone();
    washed.sockets[1].1 = Setter::Washed;
    assert_eq!(raise::size_of(def, &washed, &[person(A)], 2, 4), SIZE_LESSER, "a washed setter is no one");
    assert_eq!(raise::size_of(def, &washed, &[person(A), person(B)], 2, 4), SIZE_FULL, "a second holder is");
    // Driven: A holds at seat 0, B's Keystone stands, two hands.
    let _g = persona_bound::bound_as(1, Some(A));
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "one holder and two hands are three of four");
    assert!(w.works.grow(a, |r| r.hands_ready = 3));
    beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w));
    assert_eq!((row(&w).size, row(&w).hands_used_raise), (SIZE_LESSER, 3), "three hands at the Raise is past half");
}

#[test]
fn two_local_personas_raise_a_full_work() {
    // On O's world, A signed in at seat 0 (proven, not the owner) and seat 1 are two
    // people; with B's Keystone and two hands at each step the Work is full.
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = at_raise_with([Setter::Person(person(A)), Setter::Person(person(B)), Setter::Hand, Setter::Hand], 2, 2);
    let owner = crate::works::state::npub_of(&super::works_build::O);
    assert!(raise::hold_local(&mut w, 0, STONE, CENTRE, T0 + 390, || Some(owner.clone())));
    assert!(hold(&mut w, 1, T0 + 390));
    assert_eq!(row(&w).home_as, None, "A is not the owner: the home credit stays its own person");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO), body(1, Vec3::X)]);
    assert!(raised(&w));
    assert_eq!((row(&w).size, row(&w).hands_used_raise), (SIZE_FULL, 2));
}

#[test]
fn two_npubs_with_one_visible_name_are_two_persons() {
    let def = crate::works::def::work(1).unwrap();
    let w = at_raise_with([Setter::Person(person(A)), Setter::Hand, Setter::Hand, Setter::Hand], 1, 2);
    let mut r = w.works.get(at(&w)).unwrap().clone();
    r.hands_used_keystones = 2;
    assert_eq!(raise::size_of(def, &r, &[person(B)], 2, 4), SIZE_FULL, "keys, never names, are compared");
}

// ── Raising day ──────────────────────────────────────────────────────

#[test]
fn the_raising_sets_the_lamp_feasts_once_and_places_the_plaque_in_one_tick() {
    let mut w = at_raise();
    let life = w.places.places[&PLACE].life;
    assert!(hold(&mut w, 0, T0 + 390));
    let written = beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert_eq!(written, vec![LAMP, PLAQUE], "two block changes, this tick");
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), raise::LAMP_BLOCK);
    assert_eq!(w.get_block(PLAQUE.0, PLAQUE.1, PLAQUE.2), block::WORK_PLAQUE);
    assert_eq!(w.feast_events.iter().filter(|e| (e.0, e.1, e.2) == STONE).count(), 1, "one Feast effect");
    let r = row(&w);
    assert_eq!(r.finished_day, Some(w.places.places[&PLACE].day_marked));
    assert_eq!(r.raisings, vec![(w.places.places[&PLACE].day_marked, SIZE_LESSER)]);
    assert!(r.deeds.contains(&(DEED_AT_RAISING, 3, WorkKey::Home)), "at the raising: seat 0 is of the place");
    assert_eq!(w.places.places[&PLACE].life, (life + RAISE_SURGE).min(1_000));
    // A second beat does nothing more.
    beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
    assert_eq!(w.feast_events.iter().filter(|e| (e.0, e.1, e.2) == STONE).count(), 1);
    assert_eq!(row(&w).raisings.len(), 1);
}

#[test]
fn a_holder_not_of_the_place_counts_but_has_no_raising_deed() {
    let mut w = at_raise();
    assert!(hold(&mut w, 2, T0 + 390), "seat 2 is no person of the Town");
    beat(&mut w, T0 + 400, &[body(2, Vec3::ZERO)]);
    assert!(raised(&w));
    assert!(!row(&w).deeds.iter().any(|d| d.0 == DEED_AT_RAISING), "not of the place");
}

#[test]
fn the_raising_lifts_the_places_life_once_on_the_authority() {
    // Standalone: the works phase in the world it plays in.
    let mut w = at_raise();
    w.places.places.get_mut(&PLACE).unwrap().life = 500;
    w.places.places.get_mut(&PLACE).unwrap().life_rem = 7;
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    let p = &w.places.places[&PLACE];
    assert_eq!((p.life, p.life_rem), (500 + RAISE_SURGE, 0), "standalone: lifted once, the remainder cleared");
    beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
    assert_eq!(w.places.places[&PLACE].life, 500 + RAISE_SURGE, "a second beat lifts nothing");
    // The cap.
    let mut w = at_raise();
    w.places.places.get_mut(&PLACE).unwrap().life = 990;
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert_eq!(w.places.places[&PLACE].life, 1_000, "clamped to LIFE_MAX");
}

#[test]
fn the_raising_on_a_dedicated_server_lifts_life_through_its_tick() {
    use crate::hosted_server::{HostedServer, RemoteTransport};
    let mut hs = HostedServer::start(0, format!("works-raise-dedicated-{}", std::process::id()), 42, 0, RemoteTransport::WebSocket { port: 0 })
        .expect("dedicated server starts");
    let w = at_raise();
    let life = w.places.places[&PLACE].life;
    hs.server.world = w;
    hs.server.world.pace = 2;
    hs.server.tick_counter = T0 + 380;
    // A dedicated server has no local seat: a hold taken there has no body at its beats, and nothing is raised.
    assert!(hold(&mut hs.server.world, 0, T0 + 380));
    for _ in 0..40 {
        hs.tick();
    }
    assert!(!raised(&hs.server.world), "no local body on a dedicated server");
    assert_eq!(hs.server.world.places.places[&PLACE].life, life, "no lift");
    // The commit itself, on the server's world: lifted once.
    let a = at(&hs.server.world);
    raise::raise(&mut hs.server.world, a, &[(WorkKey::Home, Some(crate::authorship::AuthorKey::Local(0)))], 3, T0 + 420).expect("raised");
    assert_eq!(hs.server.world.places.places[&PLACE].life, (life + RAISE_SURGE).min(1_000));
}

#[test]
fn a_blocked_lamp_or_plaque_cell_holds_the_raise_with_no_effect() {
    for (cell, line) in [(LAMP, raise::CLEAR_LAMP), (PLAQUE, raise::CLEAR_PLAQUE)] {
        let mut w = at_raise();
        w.set_block(cell.0, cell.1, cell.2, block::COBBLESTONE);
        let life = w.places.places[&PLACE].life;
        assert!(hold(&mut w, 0, T0 + 390));
        let written = beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
        assert!(written.is_empty() && !raised(&w), "{line}: nothing happens");
        assert_eq!(w.places.places[&PLACE].life, life);
        assert!(w.feast_events.is_empty());
        let other = if cell == LAMP { PLAQUE } else { LAMP };
        assert_eq!(w.get_block(other.0, other.1, other.2), block::AIR, "the other cell is not written");
        assert_eq!(raise::view(&w, at(&w), T0 + 400, &[body(0, Vec3::ZERO)]).and_then(|v| v.wait), Some(line));
        // Cleared, the holds still there: the next beat raises it.
        w.set_block(cell.0, cell.1, cell.2, block::AIR);
        assert!(hold(&mut w, 0, T0 + 410));
        beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
        assert!(raised(&w), "{line}: raised once clear");
    }
}

#[test]
fn the_site_board_ticks_the_finished_work() {
    let mut w = at_raise();
    let board = (PLACE.cx * 16 + 3, BASE, PLACE.cz * 16 + 3);
    let rows = crate::site_board_client::work_rows(&w, None, board);
    assert!(rows.iter().all(|(_, done)| !done), "under way: not ticked");
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    let rows = crate::site_board_client::work_rows(&w, None, board);
    assert!(!rows.is_empty() && rows.iter().all(|(_, done)| *done), "raised: ticked ({rows:?})");
}

// ── The gift ─────────────────────────────────────────────────────────

fn raised_world(size: u8) -> World {
    let mut w = at_raise();
    let a = at(&w);
    let holders: &[raise::Present] = &[(WorkKey::Home, Some(crate::authorship::AuthorKey::Local(0)))];
    raise::raise(&mut w, a, holders, if size == SIZE_FULL { 0 } else { 3 }, T0).expect("raised");
    if size == SIZE_FULL {
        assert!(w.works.grow(a, |r| {
            r.size = SIZE_FULL;
            r.raisings = vec![(r.finished_day.unwrap(), SIZE_FULL)];
        }));
        crate::works::build::reindex(&mut w);
    }
    w
}

/// The block x of the column `chunks` chunk columns past the Town's east edge (its footprint is columns -4..=4).
fn past_east(chunks: i32) -> i32 {
    (4 + chunks) * 16 + 8
}

#[test]
fn the_lighthouse_makes_the_country_round_quiet_at_night() {
    let w = raised_world(SIZE_FULL);
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(6), 8), Some(PLACE), "6 chunks past the edge");
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(7), 8), None, "7 is past the halo");
    assert_eq!(crate::places::boons::safe_at(&w.places, 8, -10 * 16), Some(PLACE), "every side: column -10");
    assert_eq!(crate::places::boons::safe_at(&w.places, 8, -10 * 16 - 1), None, "and not -11");
}

#[test]
fn a_lesser_lighthouse_reaches_three_chunks() {
    let w = raised_world(SIZE_LESSER);
    assert_eq!(row(&w).size, SIZE_LESSER);
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(3), 8), Some(PLACE));
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(4), 8), None);
}

#[test]
fn a_halo_of_a_quiet_place_gives_nothing() {
    let mut w = raised_world(SIZE_FULL);
    w.places.places.get_mut(&PLACE).unwrap().life = 0;
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(2), 8), None);
    assert_eq!(raise::live_gift(&w, PLACE, 1), None, "and no live gift");
}

#[test]
fn a_death_in_the_halo_keeps_everything_on_a_local_seat_and_on_a_joiner_since_s9_9() {
    let mut w = raised_world(SIZE_FULL);
    w.pace = 2;
    let pos = Vec3::new(past_east(5) as f32, 80.0, 8.0);
    assert_eq!(crate::hearth_return::death_place(&w, pos), Some(PLACE), "a local seat's death in the halo is kept");
    let mut seat = crate::player_slot::PlayerSlot::new(0, pos, 1.0);
    seat.player.pos = pos;
    assert!(seat.capture_hearth_death(&w, 1_000), "kept: everything stays and the body returns at the Hearth");
    assert!(seat.hearth_return.is_some());
    let mut joiner = crate::server::ServerPlayer::new(pos);
    joiner.server_simulated = true;
    assert!(joiner.capture_hearth_death(&w, 1_000), "a joiner's death in the halo is kept too (S9-9)");
}

#[test]
fn live_gift_is_none_for_a_lost_stone_a_quiet_place_or_a_later_place_at_the_key() {
    let mut w = raised_world(SIZE_LESSER);
    assert_eq!(raise::live_gift(&w, PLACE, 1), Some(SIZE_LESSER));
    w.places.places.get_mut(&PLACE).unwrap().incarnation += 1;
    assert_eq!(raise::live_gift(&w, PLACE, 1), None, "a later Place at the key");
    crate::works::build::reindex(&mut w);
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(2), 8), None, "and no halo for it");
    w.places.places.get_mut(&PLACE).unwrap().incarnation -= 1;
    crate::works::build::reindex(&mut w);
    assert!(crate::places::boons::safe_at(&w.places, past_east(2), 8).is_some());
    w.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert_eq!(raise::live_gift(&w, PLACE, 1), None, "a lost stone");
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(2), 8), None, "the halo goes with the row");
}

#[test]
fn a_full_halo_across_a_bucket_corner_is_found_from_all_nine_buckets() {
    let mut places = crate::places::state::Places::default();
    // A Place whose 21-column halo runs from column 14 to 34 on both axes: buckets 0, 1 and 2 an axis.
    let key = PlaceKey::new(24, 24);
    let mut p = crate::places::state::Place::new(key, crate::places::state::PlaceKind::Village, 3);
    p.life = 800;
    p.life_known = true;
    p.rungs = [crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true }; 5];
    places.places.insert(key, p);
    places.set_halos(vec![Halo { source: key, incarnation: 3, min: (14, 14), max: (34, 34) }]);
    let mut seen = 0;
    for bx in 0..3 {
        for bz in 0..3 {
            let (cx, cz) = ((14 + bx * 10).clamp(14, 34), (14 + bz * 10).clamp(14, 34));
            assert_eq!(crate::places::state::halo_bucket(cx, cz), (bx, bz));
            assert_eq!(crate::places::boons::safe_at(&places, cx * 16 + 1, cz * 16 + 1), Some(key), "bucket ({bx}, {bz})");
            seen += 1;
        }
    }
    assert_eq!(seen, 9);
    assert_eq!(places.halo_buckets.len(), 9, "entered in nine buckets");
    assert_eq!(crate::places::boons::safe_at(&places, 35 * 16, 20 * 16), None, "one past its edge");
}

#[test]
fn safe_at_reads_one_halo_bucket() {
    let mut places = crate::places::state::Places::default();
    let mut halos = Vec::new();
    for i in 0..5 {
        let key = PlaceKey::new(100 * i, 0);
        let mut p = crate::places::state::Place::new(key, crate::places::state::PlaceKind::Village, 1);
        p.life = 800;
        p.life_known = true;
        p.rungs = [crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true }; 5];
        places.places.insert(key, p);
        halos.push(Halo { source: key, incarnation: 1, min: (100 * i - 10, -10), max: (100 * i + 10, 10) });
    }
    places.set_halos(halos);
    let _ = crate::places::boons::take_halos_read();
    assert_eq!(crate::places::boons::safe_at(&places, 205 * 16, 8), Some(PlaceKey::new(200, 0)));
    assert_eq!(crate::places::boons::take_halos_read(), 1, "one bucket, one halo read of five");
}

#[test]
fn the_reconcile_rebuilds_the_halo_index_and_a_reconcile_mid_raise_drops_holds() {
    let w = raised_world(SIZE_FULL);
    // Restore: the field's rows and a fresh world's Places, then the reconcile.
    let mut fresh = World::new();
    fresh.places = w.places.clone();
    fresh.places.set_halos(Vec::new());
    for x in STONE.0 - 1..=STONE.0 + 1 {
        fresh.set_block(x, STONE.1 - 1, STONE.2, block::STONE);
    }
    fresh.set_block(STONE.0, STONE.1, STONE.2, block::WORK_STONE);
    fresh.works.install(w.works.to_saved());
    crate::works::save::reconcile(&mut fresh);
    assert_eq!(crate::places::boons::safe_at(&fresh.places, past_east(6), 8), Some(PLACE), "the halo is back");

    // Mid-Raise: step and hands come back, the holds do not.
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    let saved = w.works.to_saved();
    crate::works::save::reconcile(&mut w);
    assert!(w.works_holds.is_empty(), "holds are runtime");
    let r = row(&w);
    assert_eq!((r.stage, r.step, r.hands_ready), (3, 1, 3));
    assert_eq!(saved.works[0].hands_ready, 3);
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "no hold survived the restore");
}

#[test]
fn the_window_shows_the_raise_line_and_no_number_about_a_person() {
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    let v = raise::view(&w, at(&w), T0 + 395, &[body(0, Vec3::ZERO)]).expect("in the Raise step");
    let lines = crate::works_ui::raise_lines(&v);
    assert_eq!(lines[0], "Hands on the Cornerstone: 4 of 4.");
    assert!(lines.iter().any(|l| l == crate::works_ui::RAISE_HOW_LINE));
}

// ── Mutation round ───────────────────────────────────────────────────

#[test]
fn a_home_hold_and_a_persona_hold_bound_together_later_count_once() {
    // The home credit (a hold made by hand, at seat 1) and seat 0 (A, unbound) take holds as two participants; the home credit is then bound to
    // A by another path: at the beat they are one person.
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 2);
    let a = at(&w);
    let stamp = |seat| persona_bound::Stamp::at(seat).0;
    assert!(raise::take(&mut w, a, 1, stamp(1), WorkKey::Home, &WorkKey::Home, T0 + 390));
    assert!(raise::take(&mut w, a, 0, stamp(0), person(A), &person(A), T0 + 390));
    assert!(crate::works::keys::bind_home(&mut w.works, a, &crate::works::state::npub_of(&A)));
    let bodies = [body(0, Vec3::ZERO), body(1, Vec3::X)];
    assert_eq!(raise::view(&w, a, T0 + 400, &bodies).map(|v| v.holding), Some(1), "one person");
    beat(&mut w, T0 + 400, &bodies);
    assert!(!raised(&w), "one person and two hands are three of four");
}

#[test]
fn a_hold_that_does_not_count_with_every_hand_ready_raises_nothing() {
    let mut w = at_raise();
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.hands_ready = 4));
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::new(30.0, 0.0, 0.0))]);
    assert!(!raised(&w), "a holder walked off: no real holder, hands alone raise nothing");
}

#[test]
fn a_halo_answers_only_for_its_sources_incarnation() {
    let mut w = raised_world(SIZE_FULL);
    assert!(crate::places::boons::safe_at(&w.places, past_east(2), 8).is_some());
    // A later Place at the key, before any reindex: the halo already built does not answer for it.
    w.places.places.get_mut(&PLACE).unwrap().incarnation += 1;
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(2), 8), None, "safe_at checks the incarnation");
    crate::works::build::reindex(&mut w);
    assert!(w.places.halos.is_empty(), "and the rebuild gives the later Place no halo");
}

// ── S9-7 carry-in (Codex S9-7 review) ────────────────────────────────

/// Every stage Plan of the Lighthouse stands, cell for cell, at `STONE` (the finished stages, as the Build left them).
fn stand_the_stage_plans(w: &mut World) {
    let def = crate::works::def::work(crate::works::def::LIGHTHOUSE).expect("the Lighthouse");
    for stage in &def.stages {
        let Some(name) = &stage.plan else { continue };
        let plan = crate::works::def::stage_plan(name).expect("bundled");
        let o = stage.offset;
        for c in &plan.cells {
            w.set_block(
                STONE.0 + i32::from(o[0]) + i32::from(c.rx),
                STONE.1 + i32::from(o[1]) + i32::from(c.ry),
                STONE.2 + i32::from(o[2]) + i32::from(c.rz),
                c.block_id,
            );
        }
    }
}

/// Blocker — the lamp stands on real support in the finished lamp room: raised, then the real support pass (and a few
/// works beats), the Lantern is still there, with the plaque.
#[test]
fn the_raised_lamp_stands_through_the_support_pass() {
    let mut w = at_raise();
    stand_the_stage_plans(&mut w);
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w));
    let reg = crate::block::BlockRegistry::new();
    let dropped = crate::support::settle(&mut w, &reg);
    assert!(dropped.is_empty(), "nothing drops: {dropped:?}");
    for t in 0..5 {
        beat(&mut w, T0 + 420 + t * 20, &[body(0, Vec3::ZERO)]);
        crate::support::tick_support(&mut w, &reg);
    }
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), raise::LAMP_BLOCK, "the lamp stands");
    assert_eq!(w.get_block(PLAQUE.0, PLAQUE.1, PLAQUE.2), block::WORK_PLAQUE, "and the plaque");
}

/// Major — holds that no longer count (another persona's at the same seat, released, expired) never fill the cap:
/// eight personas hold in turn at seat 0, then the owner, the ninth, holds and counts.
#[test]
fn stale_holds_never_lock_out_the_cap() {
    let _g = persona_bound::bound_as(1, Some([1; 32]));
    let mut w = at_raise();
    for i in 1..=8u8 {
        persona_bound::rebind(u64::from(i), Some([i; 32]));
        assert!(hold(&mut w, 0, T0 + 300 + u64::from(i)), "persona {i} holds");
    }
    persona_bound::rebind(9, Some(super::works_build::O));
    let owner = crate::works::state::npub_of(&super::works_build::O);
    assert!(raise::hold_local(&mut w, 0, STONE, CENTRE, T0 + 390, || Some(owner.clone())), "the owner, ninth, can hold");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w), "and the hold counts");
}

/// Major (a) — a row whose Work would reach past the world's height (the lamp 34 above a stone at 230) or below it
/// (the footing's anchor under a stone at 0) is refused by the row check, and so by the decode.
#[test]
fn a_row_whose_work_reaches_outside_the_world_is_refused() {
    let w = at_raise();
    for y in [230, 0] {
        let mut r = row(&w);
        r.stone = (STONE.0, y, STONE.2);
        r.stage_anchor = None;
        assert!(crate::works::state::check_row(&r).is_err(), "a stone at {y}");
        let blob = crate::works::save::encode(&crate::works::state::SavedWorks { works: vec![r], spills: vec![] }).unwrap();
        assert!(crate::works::save::decode(&blob).is_err(), "the decode refuses a stone at {y}");
    }
    let mut r = row(&w);
    r.stone = (STONE.0, crate::world::WORLD_HEIGHT - 1 - 39, STONE.2);
    r.stage_anchor = None;
    assert_eq!(crate::works::state::check_row(&r), Ok(()), "the tallest cell at the world's top layer");
}

/// Major (b) — the raising writes every cell or none: a row whose lamp falls past the world's height (installed
/// whole, as a restore would without the row check) raises nothing, writes no plaque and finishes nothing.
#[test]
fn a_raising_whose_lamp_is_outside_the_world_writes_nothing() {
    let mut w = at_raise();
    let mut saved = w.works.to_saved();
    let high = (STONE.0, 230, STONE.2);
    saved.works[0].stone = high;
    saved.works[0].stage_anchor = None;
    w.works.install(saved);
    w.set_block(high.0, high.1, high.2, block::WORK_STONE);
    let a = w.works.at_stone(high).unwrap();
    let life = w.places.places[&PLACE].life;
    assert!(raise::raise(&mut w, a, &[(WorkKey::Home, Some(crate::authorship::AuthorKey::Local(0)))], 3, T0 + 400).is_err(), "nothing is raised");
    assert_eq!(w.get_block(high.0, high.1 + 1, high.2 + 4), block::AIR, "no plaque");
    assert!(w.works.get(a).unwrap().under_way(), "the row is not finished");
    assert_eq!(w.places.places[&PLACE].life, life);
    assert!(w.feast_events.is_empty());
}

/// Minor — the window's wait line reads the cells now, not the last failed attempt.
#[test]
fn the_window_wait_line_reads_the_cells_now() {
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3);
    w.set_block(PLAQUE.0, PLAQUE.1, PLAQUE.2, block::COBBLESTONE);
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    let wait = |w: &World| raise::view(w, at(w), T0 + 400, &[body(0, Vec3::ZERO)]).and_then(|v| v.wait);
    assert_eq!(wait(&w), Some(raise::CLEAR_PLAQUE));
    w.set_block(PLAQUE.0, PLAQUE.1, PLAQUE.2, block::AIR);
    assert_eq!(wait(&w), None, "cleared: the window asks nothing");
    w.set_block(LAMP.0, LAMP.1, LAMP.2, block::GLASS);
    assert_eq!(wait(&w), Some(raise::CLEAR_LAMP), "blocked since: the window says so before any attempt");
}

/// Minor — a plain Use on the Cornerstone in its Raise step says how to raise it (the arm in the placement loop).
#[test]
fn a_plain_use_on_a_raising_stone_says_how_to_raise_it() {
    let src = include_str!("../game_loop.rs");
    let arm = src.find("crate::works::raise::raising_at(&self.world, (pos[0], pos[1], pos[2]))").expect("the arm");
    let body = &src[arm..arm + 800];
    let end = body.find("continue;").expect("the arm ends");
    assert!(body[..end].contains("RAISE_USE_TOAST"), "the arm toasts: {}", &body[..end]);
}

/// Minor (garden ring) — a stone whose ring bounds pass `i32` is refused at the decode, never reaching the reindex.
#[test]
fn a_stone_whose_ring_passes_i32_is_refused_at_the_decode() {
    let w = at_raise();
    for stone in [(i32::MAX, BASE, 0), (0, BASE, i32::MIN), (i32::MAX - 6, BASE, 8)] {
        let mut r = row(&w);
        r.stone = stone;
        r.stage_anchor = None;
        r.stage = 2;
        r.step = 0;
        assert!(crate::works::state::check_row(&r).is_err(), "{stone:?}");
        let blob = crate::works::save::encode(&crate::works::state::SavedWorks { works: vec![r], spills: vec![] }).unwrap();
        assert!(crate::works::save::decode(&blob).is_err(), "{stone:?}: the decode refuses it");
    }
}

/// Minor (tests) — a real save and reopen of a raised Work: the row, the plaque and the halo come back through the
/// dedicated server's writer and opener.
#[test]
fn a_raised_work_comes_back_after_a_real_save_and_reopen() {
    let _g = crate::save::WorldsRootGuard::new("works-raise-reopen");
    let mut h = super::plan_keep_save::fresh("w");
    h.server.world = raised_world(SIZE_FULL);
    h.server.world.pace = 2;
    h.server.try_save().unwrap();
    let back = super::plan_keep_save::reopen("w");
    let w = &back.server.world;
    let a = w.works.at_stone(STONE).expect("the Work is back");
    assert_eq!(w.works.get(a).unwrap().size, SIZE_FULL);
    assert_eq!(w.get_block(PLAQUE.0, PLAQUE.1, PLAQUE.2), block::WORK_PLAQUE, "the plaque");
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), raise::LAMP_BLOCK, "the lamp");
    assert_eq!(crate::places::boons::safe_at(&w.places, past_east(6), 8), Some(PLACE), "the halo is back");
}

// ── S9-7 carry-in mutation round ─────────────────────────────────────

/// Released holds alone, and expired holds alone, are pruned when a hold is taken (each prune rule on its own; seat 0
/// as persona A and seat 1 are two participants). A screen has four seats and a seat's other stamps are the way to
/// eight participants, so these rules keep the table free of dead holds
/// rather than freeing the cap; joined holds (S9-9) will lean on them.
#[test]
fn released_holds_alone_and_expired_holds_alone_are_pruned() {
    let _g = persona_bound::bound_as(1, Some(A));
    // On O's world: A at seat 0 does not bind the home credit.
    let owner = crate::works::state::npub_of(&super::works_build::O);
    let work = |w: &World| crate::works::holder::WorkRef { place: PLACE, incarnation: row(w).incarnation, id: 1 };
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 0);
    assert!(raise::hold_local(&mut w, 0, STONE, CENTRE, T0 + 10, || Some(owner.clone())));
    raise::release_local(&mut w, 0);
    assert!(hold(&mut w, 1, T0 + 11));
    assert_eq!(w.works_holds.held_for(work(&w)), 1, "the released hold is gone, though not expired");
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 0);
    assert!(raise::hold_local(&mut w, 0, STONE, CENTRE, T0 + 10, || Some(owner.clone())));
    assert!(hold(&mut w, 1, T0 + 10 + HOLD_LEASE));
    assert_eq!(w.works_holds.held_for(work(&w)), 2, "a hold exactly a lease old stays");
    assert!(hold(&mut w, 1, T0 + 11 + HOLD_LEASE));
    assert_eq!(w.works_holds.held_for(work(&w)), 1, "the expired hold is gone, though not released");
}

/// A plaque whose column this world does not hold (the stone four blocks short of a chunk edge) raises nothing and
/// writes neither cell: `set_block` would conjure an empty chunk there.
#[test]
fn a_raising_whose_plaque_column_is_absent_writes_nothing() {
    let mut w = at_raise();
    let mut saved = w.works.to_saved();
    let stone = (8, BASE, 16 * 40 + 12); // the plaque at z 16 * 40 + 16: the next chunk column, never loaded
    saved.works[0].stone = stone;
    saved.works[0].stage_anchor = None;
    w.works.install(saved);
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    w.set_block(stone.0, stone.1 + 33, stone.2, block::COBBLESTONE);
    assert!(!w.is_column_present_at(stone.0, stone.2 + 4), "the plaque's column is absent");
    let a = w.works.at_stone(stone).unwrap();
    assert_eq!(raise::raise(&mut w, a, &[(WorkKey::Home, Some(crate::authorship::AuthorKey::Local(0)))], 3, T0 + 400), Err(raise::RaiseWait::PlaqueBlocked));
    assert_eq!(w.get_block(stone.0, stone.1 + 34, stone.2), block::AIR, "no lamp");
    assert!(!w.is_column_present_at(stone.0, stone.2 + 4), "no chunk conjured");
    assert!(w.works.get(a).unwrap().under_way());
}

/// A stale hanging-lantern meta left at the lamp's cell does not make the raised lamp hang (it would drop): the lamp
/// is written standing.
#[test]
fn the_raised_lamp_stands_whatever_meta_its_cell_held() {
    let mut w = at_raise();
    stand_the_stage_plans(&mut w);
    w.set_meta(LAMP, crate::lantern::placement_meta([0, -1, 0]));
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w));
    let dropped = crate::support::settle(&mut w, &crate::block::BlockRegistry::new());
    assert!(dropped.is_empty(), "{dropped:?}");
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), raise::LAMP_BLOCK);
}

/// S9-9 carry-in (review major 1) — the plinth is taken out after the lamp-room step: the raise waits with the window's
/// line and writes nothing; the plinth put back, it raises, and the Lantern stands through the support pass.
#[test]
fn a_raise_waits_for_the_lamps_plinth_and_the_lamp_stands_once_it_is_back() {
    let mut w = at_raise();
    stand_the_stage_plans(&mut w);
    // The fixture set the row's step by hand: the indexes as a load would build them (no stale footing scan).
    crate::works::save::reconcile(&mut w);
    let under = w.get_block(LAMP.0, LAMP.1 - 1, LAMP.2);
    assert_ne!(under, block::AIR, "the lamp room has a plinth");
    w.set_block(LAMP.0, LAMP.1 - 1, LAMP.2, block::AIR);
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "held: no plinth");
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), block::AIR, "no lamp written");
    assert_eq!(w.get_block(PLAQUE.0, PLAQUE.1, PLAQUE.2), block::AIR, "no plaque written");
    let a = at(&w);
    assert_eq!(raise::view(&w, a, T0 + 400, &[body(0, Vec3::ZERO)]).and_then(|v| v.wait), Some(raise::LAMP_SUPPORT));
    assert_eq!(raise::raise(&mut w, a, &[(WorkKey::Home, Some(crate::authorship::AuthorKey::Local(0)))], 3, T0 + 400), Err(raise::RaiseWait::LampUnsupported));
    w.set_block(LAMP.0, LAMP.1 - 1, LAMP.2, under);
    assert!(hold(&mut w, 0, T0 + 410));
    beat(&mut w, T0 + 420, &[body(0, Vec3::ZERO)]);
    assert!(raised(&w), "the plinth back: raised (stage {}, step {}, ready {})", row(&w).stage, row(&w).step, row(&w).hands_ready);
    let reg = crate::block::BlockRegistry::new();
    crate::support::settle(&mut w, &reg);
    for t in 0..3 {
        crate::support::tick_support(&mut w, &reg);
        beat(&mut w, T0 + 440 + t * 20, &[body(0, Vec3::ZERO)]);
    }
    assert_eq!(w.get_block(LAMP.0, LAMP.1, LAMP.2), raise::LAMP_BLOCK, "the lamp stands");
}

// ── S9-9 piece 2a: joined holds ──────────────────────────────────────

/// A joiner's body at server `slot`, held by the connection of attach generation `generation`.
fn jbody(slot: usize, generation: u32, off: Vec3) -> SeatBody {
    SeatBody { joined: Some(generation), ..body(slot, off) }
}

fn hold_joined(w: &mut World, slot: usize, generation: u32, key: Option<[u8; 32]>, tick: u64) -> Result<(), raise::JoinedHoldRefusal> {
    raise::hold_joined(w, slot, generation, STONE, CENTRE, key.map(person), tick)
}

/// S9-10a carry-in (Codex S9-9 major 2): a hold is taken or refreshed only from within 12 blocks of the stone, so
/// eight joiners from afar cannot fill the cap and lock out a player on site, and a hold refused from afar does not
/// count after its body walks in without a fresh hold.
#[test]
fn a_hold_from_afar_takes_no_place_under_the_cap() {
    let far = CENTRE + Vec3::new(12.5, 0.0, 0.0);
    let mut w = at_raise();
    for slot in 1..=8 {
        let key = [slot as u8; 32];
        assert_eq!(
            raise::hold_joined(&mut w, slot, 7, STONE, far, Some(person(key)), T0 + 390),
            Err(raise::JoinedHoldRefusal::TooFar),
            "joiner {slot} from 12.5 blocks"
        );
    }
    let wr = crate::works::holder::WorkRef { place: row(&w).place, incarnation: row(&w).incarnation, id: row(&w).id };
    assert_eq!(w.works_holds.held_for(wr), 0, "nothing from afar is kept");
    assert!(!raise::hold_local(&mut w, 0, STONE, far, T0 + 390, || None), "a local seat from afar holds nothing either");
    assert_eq!(raise::hold_joined(&mut w, 9, 7, STONE, CENTRE + Vec3::new(12.0, 0.0, 0.0), Some(person(B)), T0 + 390), Ok(()), "on site at 12 blocks");
    // Refused from afar, then walked in with no fresh hold: nothing counts.
    let mut w = at_raise();
    assert_eq!(raise::hold_joined(&mut w, 2, 7, STONE, far, Some(person(B)), T0 + 390), Err(raise::JoinedHoldRefusal::TooFar));
    beat(&mut w, T0 + 400, &[jbody(2, 7, Vec3::ZERO)]);
    assert!(!raised(&w), "a hold refused from afar does not count when its body walks in");
    // A refresh from afar keeps nothing new either: the hold taken on site lapses with its lease.
    let mut w = at_raise();
    assert_eq!(hold_joined(&mut w, 2, 7, Some(B), T0 + 100), Ok(()));
    assert_eq!(raise::hold_joined(&mut w, 2, 7, STONE, far, Some(person(B)), T0 + 250), Err(raise::JoinedHoldRefusal::TooFar));
    beat(&mut w, T0 + 400, &[jbody(2, 7, Vec3::ZERO)]);
    assert!(!raised(&w), "the refresh from afar did not renew the lease");
}

#[test]
fn a_joined_hold_lapses_without_refresh_after_200_ticks() {
    let beat_tick = T0 + 400;
    for (age, counts) in [(HOLD_LEASE, true), (HOLD_LEASE + 1, false)] {
        let mut w = at_raise();
        assert_eq!(hold_joined(&mut w, 2, 7, Some(B), beat_tick - age), Ok(()), "the hold is taken");
        beat(&mut w, beat_tick, &[jbody(2, 7, Vec3::ZERO)]);
        assert_eq!(raised(&w), counts, "a joined hold {age} ticks old");
    }
    // Refreshed inside the lease, it keeps counting.
    let mut w = at_raise();
    assert_eq!(hold_joined(&mut w, 2, 7, Some(B), T0 + 100), Ok(()));
    assert_eq!(hold_joined(&mut w, 2, 7, Some(B), T0 + 200), Ok(()), "refreshed");
    beat(&mut w, T0 + 400, &[jbody(2, 7, Vec3::ZERO)]);
    assert!(raised(&w), "the refresh 200 ticks before the beat counts");
}

#[test]
fn a_joined_hold_is_bound_to_its_connections_visit() {
    let mut w = at_raise();
    assert_eq!(hold_joined(&mut w, 0, 7, Some(B), T0 + 390), Ok(()));
    beat(&mut w, T0 + 400, &[jbody(0, 8, Vec3::ZERO)]);
    assert!(!raised(&w), "the slot re-attached by another connection does not count the old hold");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "a local seat of the same number is not the joiner");
    raise::release_local(&mut w, 0);
    beat(&mut w, T0 + 400, &[jbody(0, 7, Vec3::ZERO)]);
    assert!(raised(&w), "a local seat's release leaves the joiner's hold; its own body counts it");
    // And the other way (a dedicated server's slot 0 is a joiner): a seat's hold is not counted by a joiner's body.
    let mut w = at_raise();
    assert!(hold(&mut w, 0, T0 + 390));
    beat(&mut w, T0 + 400, &[jbody(0, 7, Vec3::ZERO)]);
    assert!(!raised(&w), "a joiner at slot 0 is not local seat 0");
    // A new connection at the slot replaces the old one's hold before the cap.
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 0);
    assert_eq!(hold_joined(&mut w, 0, 7, Some(B), T0 + 390), Ok(()));
    assert_eq!(hold_joined(&mut w, 0, 8, Some(C), T0 + 390), Ok(()));
    assert_eq!(w.works_holds.held_for(crate::works::holder::WorkRef { place: row(&w).place, incarnation: row(&w).incarnation, id: row(&w).id }), 1, "the old visit's hold went");
}

#[test]
fn a_joined_let_go_releases_and_a_keyless_or_idle_hold_is_refused() {
    let mut w = at_raise();
    assert_eq!(hold_joined(&mut w, 2, 7, None, T0 + 390), Err(raise::JoinedHoldRefusal::NoKey), "no verified key, no hold");
    assert_eq!(
        raise::hold_joined(&mut w, 2, 7, (STONE.0 + 1, STONE.1, STONE.2), CENTRE, Some(person(B)), T0 + 390),
        Err(raise::JoinedHoldRefusal::NotRaising),
        "no Work there"
    );
    assert_eq!(hold_joined(&mut w, 2, 7, Some(B), T0 + 390), Ok(()));
    raise::release_joined(&mut w, 2, 8);
    raise::release_joined(&mut w, 2, 7);
    beat(&mut w, T0 + 400, &[jbody(2, 7, Vec3::ZERO)]);
    assert!(!raised(&w), "let go");
    let mut w = at_raise();
    assert_eq!(hold_joined(&mut w, 2, 7, Some(B), T0 + 390), Ok(()));
    raise::release_joined(&mut w, 2, 8);
    beat(&mut w, T0 + 400, &[jbody(2, 7, Vec3::ZERO)]);
    assert!(raised(&w), "another connection's let-go is not this one's");
}

/// Plan §S9-9: the host's own seat and a joiner hold the Raise together; the Keystones were three villager hands
/// of four, so it is raised lesser (call 10). (The footing laid by hand is S9-4's joined placement, already served.)
#[test]
fn a_host_and_a_joiner_raise_a_lesser_lighthouse() {
    let mut w = at_raise_with([Setter::Person(WorkKey::Home), Setter::Hand, Setter::Hand, Setter::Hand], 3, 2);
    assert!(hold(&mut w, 0, T0 + 390), "the host's seat holds");
    assert_eq!(hold_joined(&mut w, 1, 7, Some(B), T0 + 390), Ok(()), "the joiner holds");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO)]);
    assert!(!raised(&w), "the host alone is three of four");
    beat(&mut w, T0 + 400, &[jbody(1, 7, Vec3::X)]);
    assert!(!raised(&w), "the joiner alone is three of four");
    beat(&mut w, T0 + 400, &[body(0, Vec3::ZERO), jbody(1, 7, Vec3::X)]);
    assert!(raised(&w), "together they raise it");
    assert_eq!(row(&w).size, SIZE_LESSER, "three Keystone hands of four: lesser");
}

#[test]
fn a_joined_client_sends_its_hold_on_press_every_100_ticks_and_lets_go_on_release() {
    use crate::works_wire::WorkItemOp::{RaiseHold, RaiseLetGo};
    let (c, d) = ([1, 2, 3], [4, 5, 6]);
    let mut s = None;
    assert_eq!(raise::joined_hold_step(&mut s, Some(c), 10), Some((c, RaiseHold)), "the press");
    assert_eq!(raise::joined_hold_step(&mut s, Some(c), 109), None, "held, inside the refresh");
    assert_eq!(raise::joined_hold_step(&mut s, Some(c), 110), Some((c, RaiseHold)), "the refresh");
    assert_eq!(raise::joined_hold_step(&mut s, Some(d), 111), Some((d, RaiseHold)), "another stone");
    assert_eq!(raise::joined_hold_step(&mut s, None, 112), Some((d, RaiseLetGo)), "the release");
    assert_eq!(raise::joined_hold_step(&mut s, None, 113), None, "nothing more");
    assert!(raise::JOINED_REFRESH * 2 <= HOLD_LEASE, "a refresh always lands inside the lease");
}
