//! Tier 3 S9-5 — a Great Work's Keystones and sockets (plan §S9-5; Spec W §3.4, §3.5): the judge before the item is
//! taken and the judged setter carried to the commit after the write, the participant rule at the socket, villager
//! hands and their cap, the socket's lifecycle (Closed, Open, Occupied, Set, Removed, Frozen), and the movers that
//! leave a socket alone.
//!
//! The Lighthouse at `STONE` (8, BASE, 8): its four sockets are 19 above the stone, four out on each side; its lamp is
//! 34 above it and its plaque one above and four south.

use super::works_build::{alive, beats, lay_all, picked, row, A, B, BASE, C, PLACE, STONE};
use crate::block::{self, BlockRegistry};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::persona_bound;
use crate::places::state::Cell;
use crate::save::{self, WorldsRootGuard};
use crate::works::sockets::{self, Refusal, SocketState, DEED_SET_KEYSTONE, KEYSTONES_HOLD};
use crate::works::state::{Setter, WorkKey};
use crate::works::def;
use crate::world::World;

pub(crate) const S: [Cell; 4] = [(8, BASE + 19, 4), (12, BASE + 19, 8), (8, BASE + 19, 12), (4, BASE + 19, 8)];
const LAMP: Cell = (8, BASE + 34, 8);
const PLAQUE: Cell = (8, BASE + 1, 12);

fn npub(k: [u8; 32]) -> String {
    crate::works::state::npub_of(&k)
}

fn person(k: [u8; 32]) -> WorkKey {
    WorkKey::Npub(npub(k))
}

fn at(w: &World) -> usize {
    w.works.at_stone(STONE).expect("the Work")
}

/// The Lighthouse at its Keystones step, by the production path: every footing cell, then every tower cell, laid by
/// hand, and the works beats complete both Build steps.
pub(crate) fn at_keystones() -> World {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 3);
    assert_eq!((row(&w).stage, row(&w).step), (1, 0), "the tower's Build step");
    lay_all(&mut w, &[]);
    beats(&mut w, t, 3);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "the Keystones step");
    w
}

/// The Town takes its day mark for day `d`.
fn day(w: &mut World, d: u32) {
    w.places.places.get_mut(&PLACE).unwrap().day_marked = d;
}

/// The place alive on day `d`, and a works beat.
pub(crate) fn alive_day(w: &mut World, d: u32) {
    alive(w);
    day(w, d);
    beats(w, 20 * u64::from(d) * 100, 1);
}

fn hands(w: &World) -> (u8, u8) {
    let r = row(w);
    (r.hands_ready, r.hands_used_keystones)
}

fn keystones(n: u8) -> Inventory {
    let mut inv = Inventory::new();
    inv.set_slot(0, Some(ItemStack::new_block(block::WORK_KEYSTONE, n)));
    inv
}

fn held(inv: &Inventory) -> u32 {
    crate::plan::inventory_block_count(inv, block::WORK_KEYSTONE)
}

/// The placement arm's Keystone path, in its order and through its seams (`game_loop`'s local arm calls the same three:
/// `judge_keystone` -> `judge_local`, `placement_refusal`, `commit_setter`): the judge, then `between` (a sign-in
/// published there, say), then the refusal asked last thing before the debit (a refusal takes nothing), the item
/// taken, then `after_debit`, the block written as a hand placement, the judged setter committed. `None` when the cell
/// is no socket of a Work in its Keystones step (an ordinary block, placed).
fn arm_with(
    w: &mut World,
    seat: usize,
    cell: Cell,
    inv: &mut Inventory,
    owner: Option<String>,
    between: impl FnOnce(),
    after_debit: impl FnOnce(),
) -> Option<Result<Setter, Refusal>> {
    let judged = sockets::judge_local(w, seat, cell, || owner);
    between();
    if let Some(why) = sockets::placement_refusal(&judged) {
        return Some(Err(why));
    }
    assert!(inv.take_block_from_hotbar(0) == Some(block::WORK_KEYSTONE), "the item is taken");
    after_debit();
    w.place_player_block(cell.0, cell.1, cell.2, block::WORK_KEYSTONE);
    let j = judged?.expect("judged");
    assert!(sockets::commit_setter(w, &j), "committed");
    Some(Ok(j.setter))
}

pub(super) fn arm(w: &mut World, seat: usize, cell: Cell, inv: &mut Inventory, owner: Option<String>) -> Option<Result<Setter, Refusal>> {
    arm_with(w, seat, cell, inv, owner, || {}, || {})
}

fn setters(w: &World) -> Vec<(u8, Setter)> {
    let mut s = row(w).sockets;
    s.sort_by_key(|(i, _)| *i);
    s
}

fn state(w: &World, i: u8) -> SocketState {
    sockets::state(w, at(w), i).expect("a socket")
}

// ── Judge and commit ─────────────────────────────────────────────────────────────────────────

#[test]
fn a_refused_keystone_takes_nothing_spends_no_hand_and_records_no_setter() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    let before = (row(&w).sockets.clone(), hands(&w), w.works.rev(at(&w)));
    let r = arm(&mut w, 0, S[1], &mut inv, None);
    assert_eq!(r, Some(Err(Refusal::SomeoneElse)), "the home credit has set one and no hand is ready");
    assert_eq!(r.unwrap().unwrap_err().line(), "Someone else must set this one, or a villager's hand. A new day in a lively place can bring one.");
    assert_eq!(held(&inv), 3, "nothing taken");
    assert_eq!(w.get_block(S[1].0, S[1].1, S[1].2), block::AIR, "nothing written");
    assert_eq!((row(&w).sockets.clone(), hands(&w), w.works.rev(at(&w))), before, "no setter, no hand, no write");
}

#[test]
fn an_accepted_hand_keystone_takes_one_item_one_hand_and_records_hand() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    alive_day(&mut w, 1);
    assert_eq!(hands(&w), (1, 0), "a villager hand");
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Ok(Setter::Hand)));
    assert_eq!(held(&inv), 2, "one item each");
    assert_eq!(hands(&w), (0, 1), "the hand is spent");
    assert_eq!(setters(&w), vec![(0, Setter::Person(WorkKey::Home)), (1, Setter::Hand)]);
    assert_eq!(state(&w, 1), SocketState::Set(Setter::Hand));
}

/// B4 — the commit records the setter the judge carried, whatever a judge would say after the write; and it is a
/// tripwire only: a stale `rev`, a socket already set or no Keystone in the cell records nothing. (The arm is the
/// same code on a standalone game and a lending host's own seats: both play the local world.)
#[test]
fn the_commit_records_exactly_the_judged_setter() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    alive_day(&mut w, 1);
    let mut inv = keystones(4);
    // The judge says Person(Home); the commit is handed a Hand. A re-judge after the write would record Person.
    let mut j = sockets::judge_local(&mut w, 0, S[0], || None).unwrap().unwrap();
    assert_eq!(j.setter, Setter::Person(WorkKey::Home));
    j.setter = Setter::Hand;
    inv.take_block_from_hotbar(0);
    w.place_player_block(S[0].0, S[0].1, S[0].2, block::WORK_KEYSTONE);
    assert!(sockets::commit_setter(&mut w, &j));
    assert_eq!(setters(&w), vec![(0, Setter::Hand)], "exactly what was carried");
    assert_eq!(hands(&w), (0, 1));
    // A stale rev: nothing recorded, the socket stays Occupied.
    let j = sockets::judge_local(&mut w, 0, S[1], || None).unwrap().unwrap();
    assert_eq!(j.setter, Setter::Person(WorkKey::Home));
    w.works.grow(at(&w), |_| {});
    w.place_player_block(S[1].0, S[1].1, S[1].2, block::WORK_KEYSTONE);
    assert!(!sockets::commit_setter(&mut w, &j), "the row moved on");
    assert_eq!(state(&w, 1), SocketState::Occupied);
    // No Keystone in the cell: nothing recorded.
    let j = sockets::judge_local(&mut w, 0, S[2], || None).unwrap().unwrap();
    assert!(!sockets::commit_setter(&mut w, &j), "no Keystone was written");
    assert_eq!(state(&w, 2), SocketState::Open);
    // A judged commit carried to a socket that is already set (the row's rev as it stands): nothing recorded.
    let mut j = sockets::judge_local(&mut w, 0, S[2], || None).unwrap().unwrap();
    (j.socket, j.cell) = (0, S[0]);
    assert!(!sockets::commit_setter(&mut w, &j), "the socket is set");
    assert_eq!(setters(&w), vec![(0, Setter::Hand)]);
}

/// Fix round, review blocker — a sign-in published between the judge and the debit refuses the whole placement through
/// the arm's seams: nothing taken, nothing written, nothing recorded. One published after the refusal check (after the
/// debit) changes nothing: the item, the Keystone and the setter are one outcome under the judged binding.
#[test]
fn a_sign_in_published_between_the_judge_and_the_debit_takes_writes_and_records_nothing() {
    let _g = persona_bound::bound_as(5, Some(A));
    let mut w = at_keystones();
    let mut inv = keystones(4);
    let before = (row(&w).sockets.clone(), hands(&w));
    let r = arm_with(&mut w, 0, S[2], &mut inv, None, || persona_bound::rebind(6, Some(A)), || {});
    assert_eq!(r, Some(Err(Refusal::SignedIn)), "the whole placement is refused");
    assert_eq!(r.unwrap().unwrap_err().line(), crate::works::pick::SIGNED_IN_AGAIN);
    assert_eq!(held(&inv), 4, "nothing taken");
    assert_eq!(w.get_block(S[2].0, S[2].1, S[2].2), block::AIR, "nothing written");
    assert_eq!((row(&w).sockets.clone(), hands(&w)), before, "nothing recorded");
    assert_eq!(state(&w, 2), SocketState::Open);
    // Signed in as B since: B's judge, then a publication after the debit (A again): still one outcome, B's.
    persona_bound::rebind(7, Some(B));
    let r = arm_with(&mut w, 0, S[2], &mut inv, None, || {}, || persona_bound::rebind(8, Some(A)));
    assert_eq!(r, Some(Ok(Setter::Person(person(B)))));
    assert_eq!(held(&inv), 3, "one taken");
    assert_eq!(w.get_block(S[2].0, S[2].1, S[2].2), block::WORK_KEYSTONE, "written");
    assert_eq!(setters(&w), vec![(2, Setter::Person(person(B)))], "and recorded: the debit, the voxel and the setter together");
    // The game's arm asks the same seams, in this order, before its debit and after its write.
    let src = include_str!("../game_loop.rs");
    let judge = src.find("self.judge_keystone(pidx").expect("the arm judges");
    let refusal = src.find("crate::works::sockets::placement_refusal(&keystone_judged)").expect("the arm re-checks");
    let take = src.find("crate::places_client::decide_then_take(free_block").expect("the arm's debit");
    let commit = src.find("crate::works::sockets::commit_setter(&mut self.world, judged)").expect("the arm commits");
    assert!(judge < refusal && refusal < take && take < commit, "judge, re-check, debit, commit");
    assert!(src.contains("Some(block::WORK_KEYSTONE) if keystone_refusal.is_some() => keystone_refusal.map("), "the re-check's answer is the arm's refusal");
}

#[test]
fn the_judge_sees_hands_ready_change_between_the_view_and_the_edit() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    arm(&mut w, 0, S[0], &mut inv, None);
    alive_day(&mut w, 1);
    let home = WorkKey::Home;
    assert!(sockets::view(&w, at(&w), Some((&home, 0))).unwrap().hand_ready, "the window shows a hand ready");
    w.works.grow(at(&w), |r| r.hands_ready = 0);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Err(Refusal::SomeoneElse)), "the judge reads the row now");
    assert!(!sockets::view(&w, at(&w), Some((&home, 0))).unwrap().hand_ready);
    alive_day(&mut w, 2);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Ok(Setter::Hand)), "and a hand that came since");
}

// ── Two in one frame ─────────────────────────────────────────────────────────────────────────

#[test]
fn two_seats_set_two_sockets_in_one_frame_as_two_people() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    alive_day(&mut w, 1);
    let (mut a, mut b) = (keystones(1), keystones(1));
    // The arm runs one seat at a time.
    assert_eq!(arm(&mut w, 1, S[0], &mut a, None), Some(Ok(Setter::Person(WorkKey::Seat(1)))));
    assert_eq!(arm(&mut w, 2, S[1], &mut b, None), Some(Ok(Setter::Person(WorkKey::Seat(2)))), "the second seat is a second person");
    assert_eq!(hands(&w), (1, 0), "the villager's hand is not spent");
}

#[test]
fn two_keystones_from_one_seat_in_one_frame_the_second_is_refused_without_a_hand() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(2);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Err(Refusal::SomeoneElse)));
    assert_eq!(held(&inv), 1);
    assert_eq!(setters(&w).len(), 1);
}

#[test]
fn two_keystones_into_one_socket_in_one_frame_the_second_is_refused() {
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = at_keystones();
    // Two judges before either commit (the arm never interleaves; the tripwire holds anyway).
    let j1 = sockets::judge_local(&mut w, 0, S[0], || None).unwrap().unwrap();
    let j2 = sockets::judge_local(&mut w, 1, S[0], || None).unwrap().unwrap();
    assert_eq!((&j1.setter, &j2.setter), (&Setter::Person(person(A)), &Setter::Person(WorkKey::Seat(1))));
    w.place_player_block(S[0].0, S[0].1, S[0].2, block::WORK_KEYSTONE);
    assert!(sockets::commit_setter(&mut w, &j1));
    assert!(!sockets::commit_setter(&mut w, &j2), "the second finds the socket set");
    assert_eq!(setters(&w), vec![(0, Setter::Person(person(A)))]);
    // In the arm's order the second judge sees the first commit.
    assert_eq!(sockets::judge_local(&mut w, 1, S[0], || None), Some(Err(Refusal::Set)));
}

// ── The participant rule ─────────────────────────────────────────────────────────────────────

#[test]
fn home_and_its_bound_persona_set_one_person_keystone_between_them() {
    let g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(WorkKey::Home))), "seat 0 signed out");
    // Seat 0 signs in as the owner, A: the home credit binds to A first, so A has set one already.
    persona_bound::rebind(2, Some(A));
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)));
    assert_eq!(row(&w).home_as, Some(person(A)), "bound before the judge");
    assert_eq!(setters(&w), vec![(0, Setter::Person(person(A)))], "the home credit's Keystone is A's");
    alive_day(&mut w, 1);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, Some(npub(A))), Some(Ok(Setter::Hand)), "or a hand");
    // A different persona at the same seat is no second Person (fix round: one Person setter per seat per step); with
    // no hand ready it is refused.
    persona_bound::rebind(3, Some(B));
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "seat 0 has set its Person");
    drop(g);
}

#[test]
fn on_an_unowned_world_the_first_persona_binds_home_and_cannot_set_a_second_person() {
    let _g = persona_bound::bound_as(1, Some(A));
    let mut w = at_keystones();
    assert_eq!(row(&w).home_as, None, "picked by the home credit, unbound");
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(person(A)))));
    assert_eq!(row(&w).home_as, Some(person(A)), "the first proven persona bound it");
    assert_eq!(arm(&mut w, 1, S[1], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Seat(1)))), "seat 1 is not A");
    persona_bound::rebind(2, None);
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, None), Some(Err(Refusal::SomeoneElse)), "A signed out is A");
    persona_bound::rebind(3, Some(B));
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, None), Some(Err(Refusal::SomeoneElse)), "another persona at the same seat sets no second Person");
    assert_eq!(row(&w).home_as, Some(person(A)), "bound once");
}

// ── Villager hands ───────────────────────────────────────────────────────────────────────────

fn fills_alone(spend_as_they_come: bool) {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    if spend_as_they_come {
        for (d, s) in [(1, S[1]), (2, S[2]), (3, S[3])] {
            alive_day(&mut w, d);
            assert_eq!(arm(&mut w, 0, s, &mut inv, None), Some(Ok(Setter::Hand)), "day {d}");
        }
    } else {
        for d in 1..=6 {
            alive_day(&mut w, d);
        }
        assert_eq!(hands(&w), (3, 0), "saved, capped at count - 1");
        for s in &S[1..] {
            assert_eq!(arm(&mut w, 0, *s, &mut inv, None), Some(Ok(Setter::Hand)));
        }
    }
    assert_eq!(hands(&w), (0, 3));
    assert_eq!(setters(&w).len(), 4, "every socket is set: the last is never blocked");
    beats(&mut w, 100_000, 1);
    let r = row(&w);
    assert_eq!((r.stage, r.step), (2, 0), "the Garden is next");
    assert_eq!(r.deeds.iter().filter(|d| d.0 == DEED_SET_KEYSTONE).cloned().collect::<Vec<_>>(), vec![(DEED_SET_KEYSTONE, 1, WorkKey::Home)], "one person set a keystone");
    assert_eq!(r.hands_ready, 0);
    assert!(S.iter().all(|&c| state(&w, S.iter().position(|x| *x == c).unwrap() as u8) != SocketState::Open));
    assert!(matches!(state(&w, 0), SocketState::Frozen(Some(_))), "the setters are history");
}

#[test]
fn one_participant_fills_every_socket_spending_hands_as_they_accrue() {
    fills_alone(true);
}

#[test]
fn one_participant_fills_every_socket_spending_hands_as_they_accrue_saving_them() {
    fills_alone(false);
}

#[test]
fn villager_hands_never_exceed_count_minus_one_minus_used() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    for used in 0..=3u8 {
        w.works.grow(at(&w), |r| {
            r.hands_used_keystones = used;
            r.hands_ready = 0;
        });
        for d in 1..=5 {
            alive_day(&mut w, 10 * u32::from(used) + d);
        }
        assert_eq!(row(&w).hands_ready, 3 - used, "{used} used");
        assert_eq!(sockets::hand_cap(lh, &row(&w)), Some(3 - used));
    }
    // The Raise step: hands - 1 (S9-7 holds them).
    w.works.grow(at(&w), |r| {
        r.stage = 3;
        r.step = 1;
        r.hands_ready = 0;
    });
    for d in 100..110 {
        alive_day(&mut w, d);
    }
    assert_eq!(row(&w).hands_ready, 3, "a Raise of 4: at most 3 hands");
}

#[test]
fn a_hand_accrues_only_on_an_alive_day() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let p = w.places.places.get_mut(&PLACE).unwrap();
    p.life = 100;
    p.life_known = true;
    assert!(!p.alive());
    day(&mut w, 1);
    beats(&mut w, 1000, 3);
    assert_eq!(hands(&w).0, 0, "a quiet place's day gives no hand");
    assert_eq!(row(&w).last_hand_day, 1, "the day is taken all the same");
    alive(&mut w);
    beats(&mut w, 2000, 3);
    assert_eq!(hands(&w).0, 0, "alive later that day: the mark came while it was quiet (fix round, plan wording)");
    day(&mut w, 2);
    beats(&mut w, 3000, 1);
    assert_eq!(hands(&w).0, 1, "the next mark comes while it is alive");
    beats(&mut w, 4000, 3);
    assert_eq!(hands(&w).0, 1, "once a day");
    day(&mut w, 3);
    beats(&mut w, 5000, 1);
    assert_eq!(hands(&w).0, 2);
}

#[test]
fn a_hand_accrues_once_per_day_across_a_save_and_reopen() {
    let _g = WorldsRootGuard::new("works-keystones-hand-day");
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    alive_day(&mut w, 5);
    assert_eq!(hands(&w).0, 1);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("hand-day", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("hand-day", &mut back).unwrap();
    back.pace = 2;
    assert_eq!(row(&back).last_hand_day, 5);
    alive_day(&mut back, 5);
    assert_eq!(hands(&back).0, 1, "day 5's hand is not given again");
    alive_day(&mut back, 6);
    assert_eq!(hands(&back).0, 2);
}

// ── The socket's lifecycle ───────────────────────────────────────────────────────────────────

/// The tower's Build step and the Keystones step after it, with `before` run in the Build step.
fn keystones_after(before: impl FnOnce(&mut World)) -> World {
    let (mut w, _) = picked();
    lay_all(&mut w, &[]);
    let t = beats(&mut w, 20, 3);
    assert_eq!((row(&w).stage, row(&w).step), (1, 0));
    before(&mut w);
    lay_all(&mut w, &[]);
    beats(&mut w, t, 3);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "the step began whatever stood in the sockets");
    w
}

#[test]
fn a_block_pushed_into_an_open_socket_before_the_step_makes_it_occupied_and_uncounted() {
    let _g = persona_bound::bound_as(1, None);
    let s = S[0];
    let w = keystones_after(|w| {
        assert!(!sockets::socket_refuses(w, s), "Closed: an ordinary cell");
        // A piston two north of the socket pushes a stone one north of it into it.
        w.set_block(s.0, s.1, s.2 + 1, block::STONE);
        let meta = (0..6u8).find(|m| crate::piston::facing_delta(*m) == (0, 0, -1)).expect("north");
        w.set_block(s.0, s.1, s.2 + 2, block::PISTON);
        assert!(!crate::piston::extend(w, (s.0, s.1, s.2 + 2), meta).is_empty(), "pushed");
        assert_eq!(w.get_block(s.0, s.1, s.2), block::STONE);
    });
    assert_eq!(state(&w, 0), SocketState::Occupied);
    assert!(row(&w).sockets.is_empty(), "it counts for nothing");
    let v = sockets::view(&w, at(&w), None).unwrap();
    assert_eq!((v.set, v.occupied), (0, 1));
    assert!(crate::works_ui::keystone_lines(&v).iter().any(|l| l.contains(sockets::CLEAR_SOCKET)));
}

#[test]
fn a_keystone_set_before_the_keystones_step_does_not_count() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = keystones_after(|w| {
        assert_eq!(sockets::judge_local(w, 0, S[0], || None), None, "Closed: an ordinary block, no judge");
        w.place_player_block(S[0].0, S[0].1, S[0].2, block::WORK_KEYSTONE);
    });
    assert_eq!(state(&w, 0), SocketState::Occupied);
    beats(&mut w, 90_000, 2);
    assert!(row(&w).sockets.is_empty());
    assert_eq!((row(&w).stage, row(&w).step), (1, 1));
}

#[test]
fn an_operator_we_write_over_a_set_keystone_clears_its_setter() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    arm(&mut w, 0, S[0], &mut inv, None);
    alive_day(&mut w, 1);
    arm(&mut w, 0, S[1], &mut inv, None);
    assert_eq!(hands(&w), (0, 1));
    let mut changed = Vec::new();
    assert!(crate::worldedit::write_cell(&mut w, [S[1].0, S[1].1, S[1].2], block::AIR, &mut changed), "/we is never refused");
    assert!(crate::worldedit::write_cell(&mut w, [S[0].0, S[0].1, S[0].2], block::STONE, &mut changed));
    assert!(row(&w).sockets.is_empty(), "Removed");
    assert_eq!(hands(&w), (0, 0), "the hand it spent is given back to the cap (fix round)");
    assert_eq!(state(&w, 0), SocketState::Occupied);
    assert_eq!(state(&w, 1), SocketState::Open);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))), "the home credit sets none now");
}

#[test]
fn a_we_written_keystone_in_an_open_socket_counts_for_nothing() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut changed = Vec::new();
    for s in S {
        assert!(crate::worldedit::write_cell(&mut w, [s.0, s.1, s.2], block::WORK_KEYSTONE, &mut changed));
    }
    assert!(row(&w).sockets.is_empty());
    assert!((0..4).all(|i| state(&w, i) == SocketState::Occupied));
    beats(&mut w, 90_000, 2);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "four Keystones, none set: the step waits");
}

/// Fill every socket alone and complete the step.
fn frozen() -> World {
    let mut w = at_keystones();
    let mut inv = keystones(4);
    arm(&mut w, 0, S[0], &mut inv, None);
    for (d, s) in [(1, S[1]), (2, S[2]), (3, S[3])] {
        alive_day(&mut w, d);
        arm(&mut w, 0, s, &mut inv, None);
    }
    beats(&mut w, 100_000, 1);
    assert_eq!(row(&w).stage, 2);
    w
}

#[test]
fn a_frozen_setter_survives_a_we_removal() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = frozen();
    let mut changed = Vec::new();
    assert!(crate::worldedit::write_cell(&mut w, [S[2].0, S[2].1, S[2].2], block::AIR, &mut changed));
    assert_eq!(row(&w).sockets.len(), 4, "history stays");
    assert_eq!((row(&w).stage, row(&w).step), (2, 0), "the Work stays as recorded");
    assert!(!sockets::socket_refuses(&w, S[2]), "a Frozen socket guards nothing");
}

#[test]
fn a_frozen_keystone_refuses_a_survival_break() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(1);
    arm(&mut w, 0, S[0], &mut inv, None);
    assert_eq!(sockets::break_refusal(&w, S[0]), Some(KEYSTONES_HOLD), "a Set Keystone holds in the step");
    let mut changed = Vec::new();
    crate::worldedit::write_cell(&mut w, [S[1].0, S[1].1, S[1].2], block::WORK_KEYSTONE, &mut changed);
    assert_eq!(sockets::break_refusal(&w, S[1]), None, "an Occupied socket's Keystone set by nobody breaks");
    w.set_block(30, BASE, 30, block::WORK_KEYSTONE);
    assert_eq!(sockets::break_refusal(&w, (30, BASE, 30)), None, "a Keystone outside a socket is ordinary");
    let w = frozen();
    assert_eq!(sockets::break_refusal(&w, S[3]), Some(KEYSTONES_HOLD), "Frozen");
    assert_eq!(KEYSTONES_HOLD, "The keystones hold the work now.");
}

#[test]
fn restore_drops_a_setter_whose_cell_lost_its_keystone() {
    let _g = WorldsRootGuard::new("works-keystones-restore");
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(2);
    arm(&mut w, 0, S[0], &mut inv, None);
    alive_day(&mut w, 1);
    arm(&mut w, 0, S[1], &mut inv, None);
    // A write the table never heard of (a sleeping world's, say): the table out of the world while it is made.
    let works = std::mem::take(&mut w.works);
    w.set_block(S[1].0, S[1].1, S[1].2, block::AIR);
    w.works = works;
    assert_eq!(row(&w).sockets.len(), 2, "the funnel never saw it");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("restore-setter", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("restore-setter", &mut back).unwrap();
    assert_eq!(setters(&back), vec![(0, Setter::Person(WorkKey::Home))], "the setter of the emptied socket went");
    assert_eq!(hands(&back), (0, 0), "and the hand it spent is given back (fix round)");
}

// ── The movers ───────────────────────────────────────────────────────────────────────────────

#[test]
fn a_piston_cannot_push_into_or_pull_into_a_socket() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let s = S[0];
    assert!(sockets::socket_refuses(&w, s), "Open, in the step");
    let north = (0..6u8).find(|m| crate::piston::facing_delta(*m) == (0, 0, -1)).unwrap();
    w.set_block(s.0, s.1, s.2 + 1, block::STONE);
    w.set_block(s.0, s.1, s.2 + 2, block::PISTON);
    assert!(crate::piston::extend(&mut w, (s.0, s.1, s.2 + 2), north).is_empty(), "blocked");
    assert_eq!(w.get_block(s.0, s.1, s.2), block::AIR);
    assert_eq!(w.get_block(s.0, s.1, s.2 + 1), block::STONE);
    // The head reaching into the socket is blocked too.
    w.set_block(s.0, s.1, s.2 + 1, block::PISTON);
    assert!(crate::piston::extend(&mut w, (s.0, s.1, s.2 + 1), north).is_empty(), "no head in a socket");
    // A sticky piston whose head stands in the socket (put there by hand) pulls nothing into it.
    let south = (0..6u8).find(|m| crate::piston::facing_delta(*m) == (0, 0, 1)).unwrap();
    let mut changed = Vec::new();
    crate::worldedit::write_cell(&mut w, [s.0, s.1, s.2 - 1], block::STICKY_PISTON, &mut changed);
    crate::worldedit::write_cell(&mut w, [s.0, s.1, s.2], block::PISTON_HEAD, &mut changed);
    crate::worldedit::write_cell(&mut w, [s.0, s.1, s.2 + 1], block::STONE, &mut changed);
    crate::piston::retract(&mut w, (s.0, s.1, s.2 - 1), south, true);
    assert_eq!(w.get_block(s.0, s.1, s.2), block::AIR, "the head goes, nothing is pulled");
    assert_eq!(w.get_block(s.0, s.1, s.2 + 1), block::STONE);
    // The lamp cell while the Work is under way.
    w.set_block(LAMP.0, LAMP.1, LAMP.2 + 1, block::STONE);
    w.set_block(LAMP.0, LAMP.1, LAMP.2 + 2, block::PISTON);
    assert!(crate::piston::extend(&mut w, (LAMP.0, LAMP.1, LAMP.2 + 2), north).is_empty(), "the lamp cell");
    assert!(sockets::socket_refuses(&w, PLAQUE), "the plaque cell");
}

/// Fix round, review major — a sticky piston never pulls an occupant OUT of a guarded socket: stone in the socket
/// before the step and a sticky piston left extended with its head beside it; after step entry its retraction clears
/// the head and leaves the stone. A push whose column starts in the socket is blocked too (its source is a
/// destination).
#[test]
fn a_piston_cannot_pull_or_push_an_occupant_out_of_a_socket() {
    let _g = persona_bound::bound_as(1, None);
    let s = S[0];
    let north = (0..6u8).find(|m| crate::piston::facing_delta(*m) == (0, 0, -1)).unwrap();
    let piston = (s.0, s.1, s.2 + 2);
    let mut w = keystones_after(|w| {
        w.set_block(s.0, s.1, s.2, block::STONE);
        w.set_block(piston.0, piston.1, piston.2, block::STICKY_PISTON);
        assert!(!crate::piston::extend(w, piston, north).is_empty(), "extended before the step");
        assert_eq!(w.get_block(s.0, s.1, s.2 + 1), block::PISTON_HEAD);
        assert_eq!(w.get_block(s.0, s.1, s.2), block::STONE);
    });
    assert_eq!(state(&w, 0), SocketState::Occupied);
    crate::piston::retract(&mut w, piston, north, true);
    assert_eq!(w.get_block(s.0, s.1, s.2), block::STONE, "the occupant stays in the socket");
    assert_eq!(w.get_block(s.0, s.1, s.2 + 1), block::AIR, "the head is cleared, nothing pulled");
    // A push from beside the socket, its column starting in it: blocked.
    w.set_block(s.0, s.1, s.2 + 1, block::PISTON);
    assert!(crate::piston::extend(&mut w, (s.0, s.1, s.2 + 1), north).is_empty(), "no push out of a socket");
    assert_eq!(w.get_block(s.0, s.1, s.2), block::STONE);
    assert_eq!(w.get_block(s.0, s.1, s.2 - 1), block::AIR);
}

fn plan_anchor(plan: crate::plan::PlanData, at: Cell, locked: Vec<ItemStack>) -> crate::plan::ConstructionAnchorData {
    crate::plan::ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor: at,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: false,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

/// A 3 x 3 stone Plan whose centre stands in socket 0, its anchor one below and one out.
fn socket_plan(w: &mut World) -> Cell {
    let s = S[0];
    let anchor = (s.0 - 1, s.1 - 1, s.2 - 1);
    w.construction_anchors.insert(anchor, plan_anchor(crate::plan::PlanData::debug_3x3_stone(), anchor, vec![ItemStack::new_block(block::STONE, 9)]));
    anchor
}

#[test]
fn a_direct_and_a_resumed_stamp_skip_socket_cells_at_no_cost() {
    let _g = WorldsRootGuard::new("works-keystones-stamp");
    let _p = persona_bound::bound_as(1, None);
    // Direct.
    let mut w = at_keystones();
    let anchor = socket_plan(&mut w);
    let mut skipped = Vec::new();
    for _ in 0..12 {
        skipped.extend(crate::plan::tick_build_reporting(&mut w, anchor).skipped);
    }
    assert_eq!(w.get_block(S[0].0, S[0].1, S[0].2), block::AIR, "the socket is left as it is");
    assert_eq!(skipped, vec![block::STONE], "skipped, at no cost");
    let done = crate::plan::complete_build(&mut w, anchor).expect("completed");
    assert!(done.leftovers.iter().any(|s| s.item == crate::item::Item::Block(block::STONE) && s.count == 1), "its stone came back");
    // Resumed: two cells, a save and a reopen, then the same loop.
    let mut w = at_keystones();
    let anchor = socket_plan(&mut w);
    crate::plan::tick_build_reporting(&mut w, anchor);
    crate::plan::tick_build_reporting(&mut w, anchor);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("stamp-resume", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("stamp-resume", &mut back).unwrap();
    back.pace = 2;
    assert!(back.construction_anchors.contains_key(&anchor), "resumed");
    assert!(sockets::socket_refuses(&back, S[0]), "the guard is rebuilt at the restore");
    for _ in 0..12 {
        crate::plan::tick_build_reporting(&mut back, anchor);
    }
    assert_eq!(back.get_block(S[0].0, S[0].1, S[0].2), block::AIR, "a resumed stamp skips it too");
}

#[test]
fn a_plan_plaque_is_never_placed_in_a_socket() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let anchor = socket_plan(&mut w);
    for _ in 0..12 {
        crate::plan::tick_build_reporting(&mut w, anchor);
    }
    let done = crate::plan::complete_build(&mut w, anchor).expect("completed");
    let plaque = done.plaque.expect("a plaque");
    assert_ne!(plaque, S[0], "never in the socket");
    assert_eq!(w.get_block(S[0].0, S[0].1, S[0].2), block::AIR);
    assert_eq!((plaque.0, plaque.2), (S[0].0, S[0].2));
    assert!(plaque.1 > S[0].1, "the next cell up");
}

#[test]
fn a_falling_block_above_a_socket_stays_where_it_is() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let registry = BlockRegistry::new();
    let mut water = crate::water::WaterSystem::new();
    for c in [S[0], LAMP] {
        w.set_block(c.0, c.1 + 1, c.2, block::SAND);
        w.set_block(c.0, c.1 + 1, c.2 - 2, block::SAND);
        let pos = [glam::Vec3::new(c.0 as f32, c.1 as f32, c.2 as f32)];
        let max = (c.1 + 2).div_euclid(16);
        crate::falling_blocks::tick_falling_blocks(&mut w, &registry, &mut water, &pos, max);
        assert_eq!(w.get_block(c.0, c.1 + 1, c.2), block::SAND, "{c:?}: it stays");
        assert_eq!(w.get_block(c.0, c.1, c.2), block::AIR);
        assert_eq!(w.get_block(c.0, c.1, c.2 - 2), block::SAND, "the control falls");
    }
}

#[test]
fn a_no_lend_process_refuses_a_keystone_into_a_carried_socket() {
    let _g = WorldsRootGuard::new("works-keystones-asleep");
    let _p = persona_bound::bound_as(1, None);
    let w = at_keystones();
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("asleep", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let _off = crate::hosted_server::NoLendForTest::on();
    let mut back = World::new();
    back.plan_keep.set_role(crate::plan_keep::KeepRole::Asleep);
    save::load_world("asleep", &mut back).unwrap();
    assert!(back.works.is_empty());
    let r = sockets::judge_local(&mut back, 0, S[0], || None);
    assert_eq!(r, Some(Err(Refusal::Asleep)));
    assert_eq!(Refusal::Asleep.line(), crate::works::pick::ASLEEP_LINE);
    assert_eq!(sockets::judge_local(&mut back, 0, (30, BASE, 30), || None), None, "elsewhere a Keystone is a block");
}

#[test]
fn a_steps_hands_count_from_the_day_it_began() {
    let _g = persona_bound::bound_as(1, None);
    let w = keystones_after(|w| {
        alive(w);
        day(w, 7);
    });
    assert_eq!(row(&w).last_hand_day, 7, "the Keystones step began on day 7");
    let mut w = w;
    beats(&mut w, 50_000, 2);
    assert_eq!(hands(&w).0, 0, "no hand on the day it began");
    alive_day(&mut w, 8);
    assert_eq!(hands(&w).0, 1);
}

#[test]
fn two_persons_and_two_hands_complete_and_the_unspent_hand_goes() {
    // A's world; B is signed in at seat 0 (no owner, so the home credit stays unbound) and seat 1 is itself.
    let g = persona_bound::bound_as(1, Some(B));
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(person(B)))));
    for d in 1..=3 {
        alive_day(&mut w, d);
    }
    assert_eq!(hands(&w), (3, 0));
    assert_eq!(arm(&mut w, 1, S[1], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(WorkKey::Seat(1)))), "another seat is another person");
    assert_eq!(arm(&mut w, 0, S[2], &mut inv, Some(npub(A))), Some(Ok(Setter::Hand)));
    assert_eq!(arm(&mut w, 1, S[3], &mut inv, Some(npub(A))), Some(Ok(Setter::Hand)));
    assert_eq!(hands(&w), (1, 2), "one hand left unspent");
    beats(&mut w, 100_000, 1);
    let r = row(&w);
    assert_eq!((r.stage, r.step, r.hands_ready), (2, 0, 0), "the step is done and its unspent hand goes");
    assert!(r.socket_seats.is_empty(), "the seats go when the step ends");
    let set: Vec<WorkKey> = r.deeds.iter().filter(|d| d.0 == DEED_SET_KEYSTONE).map(|d| d.2.clone()).collect();
    assert_eq!(set, vec![person(B), WorkKey::Seat(1)], "Set a keystone, once for each person, never for a hand");
    drop(g);
}

/// Fix round, review major — the non-owner case: on A's world, B proven at seat 0 sets a Person Keystone; seats 1
/// and 2 are two more people. A signed in at seat 0 on A's own world binds the home credit, and takes nobody's Keystone
/// for it.
#[test]
fn on_a_non_owners_session_each_sofa_seat_is_a_person_of_its_own() {
    let g = persona_bound::bound_as(1, Some(B));
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(person(B)))));
    assert_eq!(row(&w).home_as, None, "B is not the owner: nothing binds");
    assert_eq!(arm(&mut w, 1, S[1], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(WorkKey::Seat(1)))));
    assert_eq!(arm(&mut w, 2, S[2], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(WorkKey::Seat(2)))));
    // A signs in at seat 0: the home credit binds to A, and no sofa seat's Keystone does.
    persona_bound::rebind(2, Some(A));
    assert_eq!(arm(&mut w, 0, S[3], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "seat 0 has set its Person (as B)");
    assert_eq!(row(&w).home_as, Some(person(A)));
    assert_eq!(setters(&w), vec![(0, Setter::Person(person(B))), (1, Setter::Person(WorkKey::Seat(1))), (2, Setter::Person(WorkKey::Seat(2)))]);
    drop(g);
}

/// Fix round, review major — the same seat switching identity sets one Person Keystone in the step: B proven at seat
/// 0, then signed out (the home credit), then C. Each later one is a hand or nothing, across a save and reopen; a
/// Removed Person Keystone frees its seat.
#[test]
fn one_seat_sets_one_person_keystone_whoever_it_signs_in_as() {
    let _r = WorldsRootGuard::new("works-keystones-one-seat");
    let g = persona_bound::bound_as(1, Some(B));
    let mut w = at_keystones();
    let mut inv = keystones(8);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(person(B)))));
    assert_eq!(row(&w).socket_seats, vec![(0, 0)], "the seat beside its socket");
    persona_bound::rebind(2, None);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "signed out: still seat 0");
    persona_bound::rebind(3, Some(C));
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "another persona: still seat 0");
    alive_day(&mut w, 1);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, Some(npub(A))), Some(Ok(Setter::Hand)), "a ready hand it may use");
    assert_eq!(held(&inv), 6);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("one-seat", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("one-seat", &mut back).unwrap();
    back.pace = 2;
    persona_bound::rebind(4, None);
    assert_eq!(arm(&mut back, 0, S[2], &mut inv, Some(npub(A))), Some(Err(Refusal::SomeoneElse)), "the seat is kept across a reopen");
    // B's Keystone taken out by /we: seat 0 may set a Person again.
    let mut changed = Vec::new();
    assert!(crate::worldedit::write_cell(&mut back, [S[0].0, S[0].1, S[0].2], block::AIR, &mut changed));
    assert!(row(&back).socket_seats.is_empty(), "the seat went with its setter");
    assert_eq!(arm(&mut back, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(WorkKey::Home))));
    drop(g);
}

#[test]
fn a_row_holds_each_socket_once_and_none_past_the_sockets() {
    let (w, _) = picked();
    let mut r = row(&w);
    r.sockets = vec![(0, Setter::Hand), (0, Setter::Hand)];
    assert!(crate::works::state::check_row(&r).is_err(), "a socket set twice");
    r.sockets = vec![(crate::works::state::MAX_SOCKET_ROWS as u8, Setter::Hand)];
    assert!(crate::works::state::check_row(&r).is_err(), "past the sockets");
    r.sockets = vec![(3, Setter::Hand), (0, Setter::Washed)];
    assert!(crate::works::state::check_row(&r).is_ok());
}

/// Fix round, review major — a socket index past the Work's OWN sockets (the Lighthouse has four; the global cap is
/// eight) is refused by the row check, so by the decode, the restore (the field starts empty) and every table write;
/// the step never completes on phantom sockets.
#[test]
fn a_socket_past_the_works_own_sockets_is_refused_at_decode_restore_and_write() {
    let _g = persona_bound::bound_as(1, None);
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    assert_eq!(sockets::keystones_def(lh).unwrap().3.len(), 4);
    let mut w = at_keystones();
    let phantom: Vec<(u8, Setter)> = (4..8u8).map(|i| (i, Setter::Hand)).collect();
    let mut r = row(&w);
    r.sockets = phantom.clone();
    assert_eq!(crate::works::state::check_row(&r), Err("a socket set twice or past the Work's sockets"));
    r.sockets = vec![(3, Setter::Hand)];
    assert!(crate::works::state::check_row(&r).is_ok(), "the last real socket");
    // Seat records only beside a Person setter of the same socket.
    r.sockets = vec![(0, Setter::Person(WorkKey::Home)), (1, Setter::Hand)];
    r.socket_seats = vec![(1, 0)];
    assert!(crate::works::state::check_row(&r).is_err(), "a seat beside a hand");
    r.socket_seats = vec![(0, crate::works::state::MAX_LOCAL_SEATS)];
    assert!(crate::works::state::check_row(&r).is_err(), "no such seat");
    r.socket_seats = vec![(0, 3)];
    assert!(crate::works::state::check_row(&r).is_ok());
    // Decode and restore.
    let mut bad = row(&w);
    bad.sockets = phantom.clone();
    let blob = crate::works::state::SavedWorksBlob { rows: bincode::serialize(&crate::works::testing::field(vec![bad])).unwrap() };
    assert!(crate::works::save::decode(&blob).is_err(), "the decode refuses it");
    let mut s = save::minimal_world_save_for_tests(1);
    s.works = Some(blob);
    let mut back = World::new();
    crate::works::save::restore_rows(&mut back, &s);
    assert!(back.works.is_empty(), "the restore starts the field empty");
    // A write: refused, and the beat does not advance.
    assert!(!w.works.grow(at(&w), |r| r.sockets = phantom.clone()), "the table holds every write to the row check");
    assert!(row(&w).sockets.is_empty());
    beats(&mut w, 90_000, 2);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "no phantom completes the step");
}

/// Fix round, review major — a Hand Keystone taken out before the step completes gives its hand back, so a solo Work
/// can always be finished: by `/we`, by a Creative break (the `set_block` funnel), across a save and reopen.
#[test]
fn a_removed_hand_keystone_gives_its_hand_back_and_a_solo_work_still_finishes() {
    let _r = WorldsRootGuard::new("works-keystones-hand-back");
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(8);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, None), Some(Ok(Setter::Person(WorkKey::Home))));
    for d in 1..=3 {
        alive_day(&mut w, d);
    }
    for c in &S[1..] {
        assert_eq!(arm(&mut w, 0, *c, &mut inv, None), Some(Ok(Setter::Hand)));
    }
    assert_eq!(hands(&w), (0, 3), "three hands spent; the next beat would complete the step");
    let mut changed = Vec::new();
    assert!(crate::worldedit::write_cell(&mut w, [S[3].0, S[3].1, S[3].2], block::AIR, &mut changed), "/we still writes");
    assert_eq!(hands(&w), (0, 2), "/we: the hand is given back");
    w.set_block(S[2].0, S[2].1, S[2].2, block::AIR);
    assert_eq!(hands(&w), (0, 1), "a Creative break: the hand is given back");
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("hand-back", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("hand-back", &mut back).unwrap();
    back.pace = 2;
    assert_eq!(hands(&back), (0, 1), "kept across a reopen");
    for d in 4..=5 {
        alive_day(&mut back, d);
    }
    assert_eq!(hands(&back), (2, 1), "the cap is count - 1 - used again");
    for c in [S[2], S[3]] {
        assert_eq!(arm(&mut back, 0, c, &mut inv, None), Some(Ok(Setter::Hand)));
    }
    beats(&mut back, 200_000, 1);
    assert_eq!((row(&back).stage, row(&back).step), (2, 0), "the solo Work finishes its Keystones step");
}

/// Fix round, review major — the `--no-lend` path: a Survival break of a Hand Keystone in a carried (sleeping) Work is
/// not refused there; the awake restore drops its setter and gives its hand back.
#[test]
fn a_hand_keystone_broken_in_a_no_lend_session_gives_its_hand_back_at_the_awake_restore() {
    let _r = WorldsRootGuard::new("works-keystones-hand-asleep");
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    arm(&mut w, 0, S[0], &mut inv, None);
    alive_day(&mut w, 1);
    assert_eq!(arm(&mut w, 0, S[1], &mut inv, None), Some(Ok(Setter::Hand)));
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("hand-asleep", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    {
        let _off = crate::hosted_server::NoLendForTest::on();
        let mut asleep = World::new();
        save::load_world("hand-asleep", &mut asleep).unwrap();
        assert!(asleep.works.is_empty(), "nothing in play");
        assert_eq!(sockets::break_refusal(&asleep, S[1]), None, "no break protection while asleep");
        asleep.set_block(S[1].0, S[1].1, S[1].2, block::AIR);
        save::save_world("hand-asleep", &asleep, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    }
    let mut back = World::new();
    save::load_world("hand-asleep", &mut back).unwrap();
    assert_eq!(setters(&back), vec![(0, Setter::Person(WorkKey::Home))], "the setter went");
    assert_eq!(hands(&back), (0, 0), "and its hand came back");
}

/// Fix round, review minor — the window: the count is about the Work, the rule names person or villager, and the hand
/// line shows only for a viewing seat that can use it (it has set its own Keystone).
#[test]
fn the_window_shows_a_hand_only_to_a_seat_that_can_use_it() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut inv = keystones(4);
    arm(&mut w, 0, S[0], &mut inv, None);
    alive_day(&mut w, 1);
    let (home, b) = (WorkKey::Home, WorkKey::Seat(1));
    let setter_view = sockets::view(&w, at(&w), Some((&home, 0))).unwrap();
    let lines = crate::works_ui::keystone_lines(&setter_view);
    assert_eq!(lines[0], "Keystones set: 1 of 4.", "a number about the Work");
    assert_eq!(lines[1], crate::works_ui::KEYSTONE_RULE_LINE);
    assert!(lines.iter().all(|l| l.len() <= crate::works_wire::LINE_LEN), "a joined window cuts nothing off: {lines:?}");
    assert!(lines.contains(&crate::works_ui::KEYSTONE_HAND_LINE.to_string()), "the home credit has set one: the hand is its");
    let other = sockets::view(&w, at(&w), Some((&b, 1))).unwrap();
    assert!(!other.hand_ready, "seat 1 has set none: its next Keystone is a Person's");
    assert!(!crate::works_ui::keystone_lines(&other).contains(&crate::works_ui::KEYSTONE_HAND_LINE.to_string()));
    assert!(!sockets::view(&w, at(&w), None).unwrap().hand_ready, "no viewer, no hand");
}

#[test]
fn a_hand_never_names_anyone_in_the_deeds() {
    // B, not the owner A, sets one; hands set the rest. The home credit stays unbound and is named by nothing.
    let _g = persona_bound::bound_as(1, Some(B));
    let mut w = at_keystones();
    let mut inv = keystones(4);
    assert_eq!(arm(&mut w, 0, S[0], &mut inv, Some(npub(A))), Some(Ok(Setter::Person(person(B)))));
    assert_eq!(row(&w).home_as, None);
    for (d, s) in [(1, S[1]), (2, S[2]), (3, S[3])] {
        alive_day(&mut w, d);
        assert_eq!(arm(&mut w, 0, s, &mut inv, Some(npub(A))), Some(Ok(Setter::Hand)));
    }
    beats(&mut w, 100_000, 1);
    let set: Vec<WorkKey> = row(&w).deeds.iter().filter(|d| d.0 == DEED_SET_KEYSTONE).map(|d| d.2.clone()).collect();
    assert_eq!(set, vec![person(B)]);
}

/// Fix round, review blocker — the same with a real `Publication` (what a native sign-in worker publishes): A proven,
/// judged; B published before the debit; the refusal re-check (`placement_refusal_on`) refuses the placement. Judged
/// and re-checked under one binding, it passes, and a later publication cannot split the commit.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_real_publication_between_the_judge_and_the_debit_refuses_the_placement() {
    use crate::signet::native_signer::{Binding, Provenance, Publication};
    static P: Publication = Publication::new();
    let (ka, kb) = (nostr::Keys::generate(), nostr::Keys::generate());
    let publish = |k: &nostr::Keys| P.publish(Binding { owner: k.public_key().to_hex(), session: None, provenance: Provenance::Challenged });
    let mut w = at_keystones();
    publish(&ka);
    let judged = sockets::judge_local_on(&P, &mut w, 0, S[0], || None);
    assert!(matches!(&judged, Some(Ok(j)) if j.setter == Setter::Person(WorkKey::Npub(npub(ka.public_key().to_bytes())))));
    publish(&kb);
    assert_eq!(sockets::placement_refusal_on(&P, &judged), Some(Refusal::SignedIn), "B was published since the judge");
    assert!(row(&w).sockets.is_empty(), "nothing recorded");
    let judged = sockets::judge_local_on(&P, &mut w, 0, S[0], || None);
    assert_eq!(sockets::placement_refusal_on(&P, &judged), None, "judged and re-checked under B");
    w.place_player_block(S[0].0, S[0].1, S[0].2, block::WORK_KEYSTONE);
    publish(&ka);
    assert!(sockets::commit_setter(&mut w, judged.as_ref().unwrap().as_ref().unwrap()), "the commit reads no sign-in");
    assert_eq!(setters(&w), vec![(0, Setter::Person(WorkKey::Npub(npub(kb.public_key().to_bytes()))))]);
}

/// Fix round mutation round — a handover copy holds no seat (`neutralise` drops it) and the receiver refuses one that
/// does (`check_neutral`): a seat is this machine's own.
#[test]
fn a_handover_copy_carries_no_socket_seat_and_the_receiver_refuses_one() {
    let mut row = crate::works::testing::full(PLACE, STONE);
    assert!(!row.socket_seats.is_empty());
    row.home_as = None;
    let mut blob = crate::works::save::encode(&crate::works::testing::field(vec![row]));
    crate::works::save::neutralise(&mut blob);
    let mut saved = crate::works::save::decode(blob.as_ref().unwrap()).unwrap();
    assert!(saved.works[0].socket_seats.is_empty(), "neutralised");
    assert_eq!(crate::works::save::check_neutral(&blob), Ok(()));
    saved.works[0].socket_seats = vec![(0, 0)];
    let tampered = crate::works::save::encode(&saved);
    assert_eq!(crate::works::save::check_neutral(&tampered), Err("a Work carries a working figure"), "a seat is refused");
}

// ── S9-5 carry-in (reviews/s9-5-fix-recheck-codex.md) ─────────────────────────────────────────

/// `row` refused by the decode, by the awake restore (the field starts empty) and by a table write to `w`'s row.
fn refused_everywhere(w: &mut World, bad: &crate::works::state::SavedWork, why: &str) {
    assert_eq!(crate::works::state::check_row(bad), Err(why));
    let blob = crate::works::state::SavedWorksBlob { rows: bincode::serialize(&crate::works::testing::field(vec![bad.clone()])).unwrap() };
    assert!(crate::works::save::decode(&blob).is_err(), "the decode refuses it");
    let mut s = save::minimal_world_save_for_tests(1);
    s.works = Some(blob);
    let mut back = World::new();
    crate::works::save::restore_rows(&mut back, &s);
    assert!(back.works.is_empty(), "the restore starts the field empty");
    let (seats, sockets_now, stage, step) = (bad.socket_seats.clone(), bad.sockets.clone(), bad.stage, bad.step);
    let before = row(w);
    assert!(
        !w.works.grow(at(w), |r| {
            r.sockets = sockets_now;
            r.socket_seats = seats;
            r.stage = stage;
            r.step = step;
        }),
        "the table holds every write to the row check"
    );
    assert_eq!(row(w), before, "the row is as it was");
}

/// Carry-in 1 — a seat record names a seat once (one Person setter per seat per step), and lives only while the
/// Keystones step is under way. An empty record beside Person setters (a handover's carried setters) stays legal.
#[test]
fn a_seat_record_twice_or_outside_the_keystones_step_is_refused_at_decode_restore_and_write() {
    let _g = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let mut r = row(&w);
    r.sockets = vec![(0, Setter::Person(WorkKey::Home)), (1, Setter::Person(person([7; 32])))];
    r.socket_seats = vec![(0, 0), (1, 0)];
    refused_everywhere(&mut w, &r, "a seat record beside no person's socket");
    r.socket_seats = vec![(0, 0), (1, 1)];
    assert!(crate::works::state::check_row(&r).is_ok(), "two seats, two persons");
    r.socket_seats.clear();
    assert!(crate::works::state::check_row(&r).is_ok(), "carried setters with no seat record");
    // Outside the step: before it (the tower's Build step) and after it (the garden).
    for (stage, step) in [(1, 0), (2, 0)] {
        let mut out = r.clone();
        out.stage = stage;
        out.step = step;
        assert!(crate::works::state::check_row(&out).is_ok(), "({stage}, {step}): setters with no seat record");
        out.socket_seats = vec![(0, 0)];
        refused_everywhere(&mut w, &out, "a seat record outside the Keystones step");
    }
}

/// Carry-in 2 — a gravity block in a socket of a Work in its Keystones step (Occupied) does not fall out of it, by the
/// real falling-block pass; a Keystone stays; a control beside it falls.
#[test]
fn sand_in_a_socket_does_not_fall_out_of_it() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let registry = BlockRegistry::new();
    let mut water = crate::water::WaterSystem::new();
    let (s, k) = (S[1], S[2]);
    w.set_block(s.0, s.1, s.2, block::SAND);
    w.set_block(k.0, k.1, k.2, block::WORK_KEYSTONE);
    w.set_block(s.0 + 2, s.1, s.2, block::SAND);
    for c in [s, k, (s.0 + 2, s.1, s.2)] {
        w.set_block(c.0, c.1 - 1, c.2, block::AIR);
    }
    assert_eq!(state(&w, 1), SocketState::Occupied);
    let pos = [glam::Vec3::new(s.0 as f32, s.1 as f32, s.2 as f32)];
    for _ in 0..3 {
        crate::falling_blocks::tick_falling_blocks(&mut w, &registry, &mut water, &pos, (s.1 + 2).div_euclid(16));
    }
    assert_eq!(w.get_block(s.0, s.1, s.2), block::SAND, "the sand stays in its socket");
    assert_eq!(w.get_block(s.0, s.1 - 1, s.2), block::AIR, "nothing fell below it");
    assert_eq!(state(&w, 1), SocketState::Occupied);
    assert_eq!(w.get_block(k.0, k.1, k.2), block::WORK_KEYSTONE, "a Keystone stays");
    assert_eq!(w.get_block(s.0 + 2, s.1, s.2), block::AIR, "the control fell");
}

/// Carry-in 3 — the stage list makes no claim the rule does not hold: no "each by someone different" (a villager's
/// hand sets one beside a person's), before and after the Work is picked.
#[test]
fn the_stage_list_does_not_claim_each_keystone_is_someone_different() {
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    let lines = crate::works_ui::stage_lines(lh).join("\n");
    assert!(lines.contains("set 4 Keystones"), "{lines}");
    assert!(!lines.contains("someone different"), "{lines}");
}

/// S9-6 carry-in (review minor) — the landing-side refusal through the real mover over several passes: sand two above
/// an open socket falls one cell (into air that is no socket) and then stays, never entering the socket; a control two
/// above plain air falls all the way.
#[test]
fn sand_falling_onto_an_open_socket_stops_above_it() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_keystones();
    let registry = BlockRegistry::new();
    let mut water = crate::water::WaterSystem::new();
    let s = S[3];
    let control = (s.0, s.1, s.2 - 2);
    assert_eq!(state(&w, 3), SocketState::Open);
    for c in [s, control] {
        w.set_block(c.0, c.1 + 2, c.2, block::SAND);
        w.set_block(c.0, c.1 + 1, c.2, block::AIR);
        w.set_block(c.0, c.1, c.2, block::AIR);
    }
    w.set_block(control.0, control.1 - 1, control.2, block::STONE);
    let pos = [glam::Vec3::new(s.0 as f32, s.1 as f32, s.2 as f32)];
    for _ in 0..4 {
        crate::falling_blocks::tick_falling_blocks(&mut w, &registry, &mut water, &pos, (s.1 + 3).div_euclid(16));
    }
    assert_eq!(w.get_block(s.0, s.1 + 1, s.2), block::SAND, "it fell one cell and stopped above the socket");
    assert_eq!(w.get_block(s.0, s.1, s.2), block::AIR, "the socket stays open");
    assert_eq!(state(&w, 3), SocketState::Open);
    assert_eq!(w.get_block(control.0, control.1, control.2), block::SAND, "the control fell to the stone");
}

/// Bold plan test (§S9-9, call 11): a Work carried to a dedicated server at its Keystones step (its rows through the
/// save field and a restore) waits there with nobody in it: no villager hand comes in these beats. Its people finish it
/// by joining (`hosted_server::works_founders_away_tests`).
#[test]
fn a_work_carried_to_a_dedicated_server_waits_at_its_keystones_step() {
    use crate::hosted_server::{HostedServer, RemoteTransport};
    let mut w = at_keystones();
    let blob = crate::works::save::capture(&w).expect("a keeping world writes its Works");
    w.works.clear();
    w.works.install(crate::works::save::decode(&blob).expect("the carried rows decode"));
    crate::works::save::reconcile(&mut w);
    assert_eq!((row(&w).stage, row(&w).step), (1, 1), "carried at its Keystones step");
    let mut hs = HostedServer::start(0, format!("works-keystones-dedicated-{}", std::process::id()), 42, 0, RemoteTransport::WebSocket { port: 0 })
        .expect("dedicated server starts");
    hs.server.world = w;
    hs.server.tick_counter = 40_000;
    for _ in 0..2_000 {
        hs.tick();
    }
    let r = row(&hs.server.world);
    assert_eq!((r.stage, r.step), (1, 1), "still at its Keystones step after a hundred beats");
    assert_eq!(r.hands_ready, 0, "no villager hand came");
    assert!(r.sockets.iter().all(|(_, s)| !matches!(s, Setter::Hand)), "no socket set by a hand");
}
