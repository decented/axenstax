//! Tier 3 — each local seat is a person of its own in a Great Work (`WorkKey::Seat`; Spec W §3.5): two people on one
//! sofa set two Keystones, hold as two and raise a full Work, thank each other and light a Ribbon each; the owner
//! signed out and in again is still one person; a seat is the chair, so it stays one participant when it changes
//! hands; and a sofa seat never leaves the machine (handover, fork, export, import).
//!
//! The Lighthouse at `STONE` in the Town at `PLACE`, whose people are seats 0 and 1.

use glam::Vec3;

use super::works_build::{actor, bag, beats, person, picked, row, site_world, start_as, A, B, BASE, C, PLACE, STONE};
use super::works_keystones::{alive_day, arm, at_keystones, S};
use super::works_raise::{at_raise_with, T0};
use crate::authorship::AuthorKey;
use crate::block;
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::persona_bound;
use crate::save::{self, WorldsRootGuard};
use crate::works::holder::Holder;
use crate::works::names::{self, Route};
use crate::works::plaque::{self, RibbonArm, RibbonEdit, ThanksRefusal};
use crate::works::raise::{self, SeatBody, DEED_AT_RAISING, SIZE_LESSER};
use crate::works::sockets::{Refusal, DEED_SET_KEYSTONE};
use crate::works::state::{self, SavedWork, Setter, Thanks, WorkKey, MAX_LOCAL_SEATS, SIZE_FULL};
use crate::works::{build, keys, save as wsave, testing};
use crate::world::World;

const SOFA: WorkKey = WorkKey::Seat(1);

fn at(w: &World) -> usize {
    w.works.at_stone(STONE).expect("the Work")
}

fn npub(k: [u8; 32]) -> String {
    state::npub_of(&k)
}

fn keystones() -> Inventory {
    let mut inv = Inventory::new();
    inv.set_slot(0, Some(ItemStack::new_block(block::WORK_KEYSTONE, 8)));
    inv
}

/// Beside the stone, in reach.
fn feet() -> Vec3 {
    Vec3::new(STONE.0 as f32 + 0.5, STONE.1 as f32 + 0.5, STONE.2 as f32 + 0.5)
}

fn body(seat: usize) -> SeatBody {
    SeatBody { seat, feet: feet(), alive: true, joined: None }
}

fn guest(slot: usize) -> SeatBody {
    SeatBody { joined: Some(1), ..body(slot) }
}

fn hold(w: &mut World, seat: usize, tick: u64, owner: Option<[u8; 32]>) -> bool {
    raise::hold_local(w, seat, STONE, feet(), tick, || owner.map(npub))
}

fn holding(w: &World, tick: u64, bodies: &[SeatBody]) -> u8 {
    raise::view(w, at(w), tick, bodies).expect("the Raise step").holding
}

fn deeds(w: &World, kind: u8) -> Vec<WorkKey> {
    row(w).deeds.iter().filter(|d| d.0 == kind).map(|d| d.2.clone()).collect()
}

/// The Raise step with one Person Keystone for seat 0 and one for seat 1, and `ready` hands ready.
fn sofa_raise(ready: u8) -> World {
    at_raise_with([Setter::Person(WorkKey::Home), Setter::Person(SOFA), Setter::Hand, Setter::Hand], 2, ready)
}

// ── Two people on one sofa ───────────────────────────────────────────

#[test]
fn two_people_side_by_side_set_their_own_keystones_and_raise_the_full_work() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones();
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    assert_eq!(arm(&mut w, 1, S[1], &mut inv, None), Some(Ok(Setter::Person(SOFA))), "never 'Someone else must set this one.'");
    // One each: either seat's second is a villager's hand, or nobody's.
    for seat in [0, 1] {
        assert_eq!(arm(&mut w, seat, S[2], &mut inv, None), Some(Err(Refusal::SomeoneElse)), "seat {seat} has set its own");
    }
    alive_day(&mut w, 1);
    alive_day(&mut w, 2);
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, None), Some(Ok(Setter::Hand)));
    assert_eq!(arm(&mut w, 1, S[3], &mut inv, None), Some(Ok(Setter::Hand)));
    beats(&mut w, 100_000, 1);
    assert_eq!(deeds(&w, DEED_SET_KEYSTONE), vec![WorkKey::Home, SOFA], "both are named for it");

    // On to the Raise step, with the Keystones as they were set.
    let setters: Vec<Setter> = row(&w).sockets.into_iter().map(|(_, s)| s).collect();
    let mut w = at_raise_with(setters.try_into().expect("four sockets"), 2, 2);
    assert!(hold(&mut w, 0, T0 + 390, None) && hold(&mut w, 1, T0 + 390, None));
    crate::works::phase::run_with(&mut w, T0 + 400, &[body(0), body(1)]);
    assert!(!row(&w).under_way(), "two people and two hands raise it");
    assert_eq!(row(&w).size, SIZE_FULL);
    assert_eq!(deeds(&w, DEED_AT_RAISING), vec![WorkKey::Home, SOFA], "both were at the raising");
}

#[test]
fn one_seat_holding_twice_is_one_person() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = sofa_raise(2);
    let bodies = [body(0), body(1)];
    assert!(hold(&mut w, 1, T0 + 380, None));
    raise::release_local(&mut w, 1);
    assert!(hold(&mut w, 1, T0 + 385, None) && hold(&mut w, 1, T0 + 390, None));
    assert_eq!(holding(&w, T0 + 400, &bodies), 1, "let go and held again");
    crate::works::phase::run_with(&mut w, T0 + 400, &bodies);
    assert!(row(&w).under_way(), "one person and two hands are three of four");
}

#[test]
fn a_seat_moved_up_when_another_leaves_is_not_held_twice() {
    // Seats 1 and 2 hold; the player at seat 1 leaves, so the one at seat 2 is at seat 1 now. The old seat 2 has no
    // body: its hold counts for nothing.
    let _g = persona_bound::bound_as(1, None);
    let mut w = sofa_raise(0);
    assert!(hold(&mut w, 1, T0 + 385, None) && hold(&mut w, 2, T0 + 385, None));
    assert_eq!(holding(&w, T0 + 390, &[body(0), body(1), body(2)]), 2);
    assert!(hold(&mut w, 1, T0 + 391, None));
    assert_eq!(holding(&w, T0 + 400, &[body(0), body(1)]), 1);
}

// ── Never counted twice ──────────────────────────────────────────────

#[test]
fn the_owner_signed_out_then_in_is_one_person_beside_a_sofa_seat() {
    let _g = persona_bound::bound_as(1, None);
    // Keystones: signed out, then in as A, the owner.
    let mut w = at_keystones();
    let mut inv = keystones();
    let owner = || Some(npub(A));
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, owner()), Some(Ok(Setter::Person(WorkKey::Home))));
    assert_eq!(arm(&mut w, 1, S[1], &mut inv, owner()), Some(Ok(Setter::Person(SOFA))));
    persona_bound::rebind(2, Some(A));
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, owner()), Some(Err(Refusal::SomeoneElse)));
    let by: Vec<Setter> = row(&w).sockets.into_iter().map(|(_, s)| s).collect();
    assert_eq!(by, vec![Setter::Person(person(A)), Setter::Person(SOFA)], "the home credit became A; the sofa seat did not");

    // Holds: the same, and out again.
    persona_bound::rebind(3, None);
    let mut w = sofa_raise(1);
    assert!(hold(&mut w, 0, T0 + 380, Some(A)) && hold(&mut w, 1, T0 + 380, Some(A)));
    persona_bound::rebind(4, Some(A));
    assert!(hold(&mut w, 0, T0 + 385, Some(A)));
    let bodies = [body(0), body(1)];
    assert_eq!(holding(&w, T0 + 390, &bodies), 2, "A and the sofa seat");
    assert_eq!(row(&w).home_as, Some(person(A)));
    persona_bound::rebind(5, None);
    assert!(hold(&mut w, 0, T0 + 391, Some(A)));
    assert_eq!(holding(&w, T0 + 400, &bodies), 2, "still two");
    crate::works::phase::run_with(&mut w, T0 + 400, &bodies);
    assert!(row(&w).under_way(), "two people and one hand are three of four");
}

#[test]
fn a_place_with_two_sofa_seats_and_one_guest_is_three_people() {
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = sofa_raise(0);
    assert!(hold(&mut w, 0, T0 + 390, Some(A)) && hold(&mut w, 1, T0 + 390, Some(A)));
    assert_eq!(raise::hold_joined(&mut w, 5, 1, STONE, feet(), keys::joiner(Some(C)), T0 + 390), Ok(()));
    assert_eq!(holding(&w, T0 + 400, &[body(0), body(1), guest(5)]), 3);
    // The owner's persona again, joined from another machine: no fourth person.
    assert_eq!(raise::hold_joined(&mut w, 6, 1, STONE, feet(), keys::joiner(Some(A)), T0 + 391), Ok(()));
    let bodies = [body(0), body(1), guest(5), guest(6)];
    assert_eq!(holding(&w, T0 + 400, &bodies), 3, "A at the keyboard and A joined are one person");
    crate::works::phase::run_with(&mut w, T0 + 400, &bodies);
    assert!(row(&w).under_way(), "three of four");
    // And a visiting machine's second seat, which has no verified key, holds nothing.
    assert!(raise::hold_joined(&mut w, 7, 1, STONE, feet(), keys::joiner(None), T0 + 400).is_err());
}

// ── Seats changing hands, and saves ──────────────────────────────────

#[test]
fn another_player_at_the_same_seat_next_session_is_the_same_participant_with_no_name() {
    let _root = WorldsRootGuard::new("works-sofa-hands");
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones();
    assert_eq!(arm(&mut w, 1, S[0], &mut inv, None), Some(Ok(Setter::Person(SOFA))));
    let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("sofa", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("sofa", &mut back).unwrap();
    assert_eq!(row(&back), row(&w), "a sofa seat is saved as itself");
    assert_eq!(arm(&mut back, 1, S[1], &mut inv, None), Some(Err(Refusal::SomeoneElse)), "the chair has set one");
    assert_eq!(arm(&mut back, 0, S[1], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))), "seat 0 has not");
    // Never a name or a number, whoever sits there and whatever the roster says.
    back.places.roster.set([(AuthorKey::Local(1), "Ada".to_string())]);
    for route in [Route::Local, Route::Joined] {
        assert_eq!(names::label(&back, PLACE, &SOFA, route), names::A_HOME_PLAYER);
        assert_eq!(names::label(&back, PLACE, &WorkKey::Seat(3), route), names::A_HOME_PLAYER);
    }
}

/// The key is appended: every older row keeps its bytes.
#[test]
fn the_saved_tags_are_append_only() {
    let tag = |k: &WorkKey| bincode::serialize(k).unwrap()[..4].to_vec();
    assert_eq!(tag(&person(A)), [0, 0, 0, 0]);
    assert_eq!(bincode::serialize(&WorkKey::Home).unwrap(), [1, 0, 0, 0]);
    assert_eq!(bincode::serialize(&WorkKey::Someone).unwrap(), [2, 0, 0, 0]);
    assert_eq!(bincode::serialize(&SOFA).unwrap(), [3, 0, 0, 0, 1]);
}

/// A Work saved under way before a sofa seat was a person: its seat 1 Keystone reads as the home credit's, or the
/// owner's once bound. The seat record beside it says whose it was, so after the load seat 0 may set its own.
#[test]
fn an_older_save_gives_a_sofa_seats_keystone_back_to_the_seat() {
    let _g = persona_bound::bound_as(1, Some(A));
    for bound in [false, true] {
        let _root = WorldsRootGuard::new("works-sofa-old");
        let mut w = at_keystones();
        let i = at(&w);
        let credited = if bound { person(A) } else { WorkKey::Home };
        assert!(w.works.grow(i, |r| {
            r.home_as = bound.then(|| person(A));
            r.sockets = vec![(0, Setter::Person(credited.clone())), (1, Setter::Hand)];
            r.socket_seats = vec![(0, 1)];
            r.hands_used_keystones = 1;
        }));
        for c in &S[..2] {
            w.set_block(c.0, c.1, c.2, block::WORK_KEYSTONE);
        }
        let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(8.0, 90.0, 8.0), 1.0);
        save::save_world("old", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
        let mut back = World::new();
        save::load_world("old", &mut back).unwrap();
        assert_eq!(row(&back).sockets, vec![(0, Setter::Person(SOFA)), (1, Setter::Hand)], "bound {bound}");
        let mut inv = keystones();
        assert_eq!(arm(&mut back, 1, S[2], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "the seat has set one");
        assert_eq!(arm(&mut back, 0, S[2], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(person(A)))), "the owner had not");
    }
}

/// A stage build a sofa seat started before it was a person of its own names the home credit; the anchor names the
/// seat that paid, so that seat still stops it and no other does.
#[test]
fn a_sofa_seat_still_stops_a_build_it_started_in_an_older_save() {
    for starter in [WorkKey::Home, person(A)] {
        let (mut w, _) = picked();
        start_as(&mut w, &actor(1, None), &mut bag(545, 2), None).unwrap();
        let i = at(&w);
        assert!(w.works.grow(i, |r| {
            r.home_as = matches!(starter, WorkKey::Npub(_)).then(|| starter.clone());
            r.stage_starter = Some(starter.clone());
        }));
        for (seat, persona, may) in [(0, None, false), (0, Some(A), false), (2, None, false), (1, None, true)] {
            assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(seat), &keys::local(usize::from(seat), persona)), Some(may), "seat {seat}");
        }
        assert!(build::stop(&mut w, STONE, &AuthorKey::Local(1), &SOFA, &mut Inventory::new()).is_ok());
    }
    // A persona's own build is never a sofa seat's to stop.
    let mut w = site_world();
    let pick = crate::works::pick::Request { id: crate::works::def::LIGHTHOUSE, stone: STONE, owner: None, tick: 400, day: 3 };
    crate::works::pick::pick(&mut w, &block::BlockRegistry::new(), &actor(1, None), &pick).expect("seat 1 chooses");
    assert_eq!(deeds(&w, crate::works::pick::DEED_CHOSE), vec![SOFA], "Chose it, as itself");
    start_as(&mut w, &actor(0, Some(B)), &mut bag(545, 2), None).unwrap();
    assert_eq!(build::may_stop(&w, STONE, &AuthorKey::Local(1), &SOFA), Some(false));
}

// ── Thanks, the light, Ribbons ───────────────────────────────────────

/// A raised Work with the home credit and the sofa seat on its list.
fn raised() -> World {
    let mut w = sofa_raise(2);
    assert!(hold(&mut w, 0, T0 + 390, None) && hold(&mut w, 1, T0 + 390, None));
    crate::works::phase::run_with(&mut w, T0 + 400, &[body(0), body(1)]);
    assert!(!row(&w).under_way());
    w
}

fn thank(w: &mut World, seat: usize, to: &WorkKey) -> Result<(), ThanksRefusal> {
    let h = Holder::open(w, seat, STONE, 1, 0);
    plaque::thank(w, seat, &h, to, 0, 12, || None)
}

#[test]
fn two_people_on_one_sofa_thank_each_other_and_hang_a_ribbon_each() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = raised();
    let offered = |w: &World, giver: &WorkKey| -> Vec<(WorkKey, String)> { plaque::offer(w, at(w), giver).map_or_else(Vec::new, |o| o.to) };
    assert_eq!(offered(&w, &WorkKey::Home), vec![(SOFA, names::A_HOME_PLAYER.to_string())], "a home player, with no name");
    assert_eq!(offered(&w, &SOFA), vec![(WorkKey::Home, names::A_HOME_PLAYER.to_string())]);
    assert_eq!(thank(&mut w, 1, &SOFA), Err(ThanksRefusal::NotThankable), "never oneself");
    assert_eq!(thank(&mut w, 0, &SOFA), Ok(()));
    assert_eq!(thank(&mut w, 1, &WorkKey::Home), Ok(()));
    assert_eq!(thank(&mut w, 1, &WorkKey::Home), Err(ThanksRefusal::Given), "one each");
    // Each has the other's Ribbon to hang, once.
    for (seat, from, x) in [(0usize, SOFA, 14), (1, WorkKey::Home, 15)] {
        let cell = (x, BASE, 14);
        let arm = RibbonArm { holder: Holder::open(&w, seat, STONE, 2, 0), from: from.clone() };
        let gate = RibbonEdit { creative: false, edit: true, on: (cell.0, cell.1 - 1, cell.2) };
        assert_eq!(plaque::place_ribbon(&mut w, seat, &arm, cell, gate), Ok(()), "seat {seat}");
        assert!(row(&w).ribbons.contains(&(cell, from)));
    }
    assert!(state::check_row(&row(&w)).is_ok(), "and the next load keeps the row");
}

#[test]
fn signing_in_never_leaves_a_thanks_to_oneself_or_two_from_one_person() {
    // Signed out, the owner was thanked by A and thanked B; A is the owner, and had thanked B too.
    let (mut w, i) = picked();
    let t = |from: WorkKey, to: WorkKey, day| Thanks { from, to, part: 0, day };
    assert!(w.works.grow(i, |r| {
        r.thanks = vec![t(person(B), WorkKey::Home, 1), t(person(A), WorkKey::Home, 2)];
        r.ribbons = vec![((14, BASE, 14), person(B))];
    }));
    assert!(keys::bind_home(&mut w.works, i, &npub(A)));
    assert_eq!(row(&w).thanks, vec![t(person(B), person(A), 1)], "none to oneself");
    assert_eq!(row(&w).ribbons.len(), 1);
    let (mut w, i) = picked();
    assert!(w.works.grow(i, |r| r.thanks = vec![t(WorkKey::Home, person(B), 1), t(person(A), person(B), 2), t(SOFA, WorkKey::Home, 3)]));
    assert!(keys::bind_home(&mut w.works, i, &npub(A)), "the bind is never refused for it");
    assert_eq!(row(&w).thanks, vec![t(person(A), person(B), 1), t(SOFA, person(A), 3)], "the first stays; the sofa seat's is its own");
}

// ── Leaving the machine ──────────────────────────────────────────────

fn crosses(w: &SavedWork) -> bool {
    w.keys().into_iter().any(|k| matches!(k, WorkKey::Seat(_) | WorkKey::Home))
}

#[test]
fn a_sofa_seat_never_leaves_the_machine() {
    let mut full = testing::full(PLACE, STONE);
    full.deeds.push((0, 0, SOFA));
    full.thanks = vec![
        Thanks { from: WorkKey::Home, to: SOFA, part: 0, day: 1 },
        Thanks { from: SOFA, to: WorkKey::Home, part: 0, day: 2 },
        Thanks { from: person(A), to: SOFA, part: 0, day: 3 },
    ];
    full.ribbons = vec![((1, BASE, 1), WorkKey::Home), ((2, BASE, 1), SOFA), ((3, BASE, 1), person(A))];
    assert!(state::check_row(&full).is_ok() && crosses(&full), "positive control");
    let own = wsave::encode(&testing::field(vec![full]));
    assert!(wsave::check_neutral(&own).is_err(), "the receiver refuses a copy that was never neutralised");

    let mut sent = own.clone();
    wsave::neutralise(&mut sent);
    let rows = wsave::decode(sent.as_ref().expect("the field")).expect("the neutral copy reads").works;
    assert!(!crosses(&rows[0]));
    let givers: Vec<&WorkKey> = rows[0].thanks.iter().map(|t| &t.from).collect();
    assert_eq!(givers, [&WorkKey::Someone, &person(A)], "the two are one nobody now, with one thanks");
    assert_eq!(rows[0].ribbons.len(), 2, "and one Ribbon for each thanks");
    assert_eq!(wsave::check_neutral(&sent), Ok(()));

    for boundary in [wsave::Boundary::Fork, wsave::Boundary::Export, wsave::Boundary::Import] {
        let mut washed = own.clone();
        wsave::wash(&mut washed, boundary);
        let rows = wsave::decode(washed.as_ref().expect("the field")).expect("the washed copy reads").works;
        assert!(rows[0].keys().is_empty(), "no person and no seat");
    }
}

#[test]
fn a_seat_this_machine_cannot_have_is_refused() {
    for (seat, ok) in [(0, false), (1, true), (MAX_LOCAL_SEATS - 1, true), (MAX_LOCAL_SEATS, false), (u8::MAX, false)] {
        let mut r = testing::chosen(PLACE, STONE);
        r.deeds.push((0, 0, WorkKey::Seat(seat)));
        assert_eq!(state::check_row(&r).is_ok(), ok, "seat {seat}");
        if usize::from(seat) > 0 {
            assert_eq!(keys::local(usize::from(seat), None), if ok { WorkKey::Seat(seat) } else { WorkKey::Home }, "never an unsavable key");
        }
    }
}

#[test]
fn a_second_controller_lets_one_person_raise_a_full_work_and_one_seat_never_does() {
    // Accepted: it is their own world and nothing is convertible.
    let _g = persona_bound::bound_as(1, None);
    assert_eq!(row(&raised()).size, SIZE_FULL);
    let mut w = at_raise_with([Setter::Person(SOFA), Setter::Hand, Setter::Hand, Setter::Hand], 3, 3);
    assert!(hold(&mut w, 1, T0 + 390, None));
    crate::works::phase::run_with(&mut w, T0 + 400, &[body(0), body(1)]);
    assert_eq!(row(&w).size, SIZE_LESSER, "one seat and the village's hands");
}
