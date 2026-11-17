//! Freedom from hunger (T §6.1, §6.5): the question every call site asks, and what a fed body
//! does. Pure: `boons_at` over a table, `combat::PlayerCombat` and `item_actions::eat`.

use super::boons::boons_at;
use super::state::*;
use super::tests::{key, table};
use crate::combat::{
    health_regen_interval, hunger_drain_interval, PlayerCombat, HEALTH_REGEN_INTERVAL_FED_TICKS,
    HEALTH_REGEN_INTERVAL_TICKS, HUNGER_DRAIN_INTERVAL_FED_TICKS, HUNGER_DRAIN_INTERVAL_TICKS,
};
use crate::item_actions::{eat, food_worth};

/// A block column inside the table's first Place (the Hearth's own).
const INSIDE: (i32, i32) = (8, 8);
const PACE: u8 = 2;

fn camp() -> Places {
    let mut t = table(&[(0, 0)]);
    let p = t.places.get_mut(&key(0, 0)).unwrap();
    p.life_known = true;
    p.life = 900;
    p.rungs[Rung::Food.index()] = RungState { progress: FULL, plentiful: true };
    t
}

fn fed(t: &Places, turn: u8, x: i32, z: i32) -> bool {
    boons_at(t, turn, x, z).fed
}

#[test]
fn fed_in_a_standing_camp_and_nowhere_else() {
    let mut t = camp();
    assert!(fed(&t, PACE, INSIDE.0, INSIDE.1), "a body in an alive place whose Food is Plentiful");
    assert!(fed(&t, PACE, 4 * 16, 4 * 16), "the edge of the 9 x 9 footprint");
    assert!(!fed(&t, PACE, 5 * 16 + 8, 8), "outside every place");
    // A quiet place: the freedoms are suspended, not lost.
    t.places.get_mut(&key(0, 0)).unwrap().life = 100;
    assert!(!fed(&t, PACE, INSIDE.0, INSIDE.1), "quiet");
    t.places.get_mut(&key(0, 0)).unwrap().life = 900;
    assert!(fed(&t, PACE, INSIDE.0, INSIDE.1));
    // Food not Plentiful (a Turning rung is not enough).
    t.places.get_mut(&key(0, 0)).unwrap().rungs[Rung::Food.index()] = RungState { progress: FULL / 2, plentiful: false };
    assert!(!fed(&t, PACE, INSIDE.0, INSIDE.1), "a place still turning is short");
}

#[test]
fn creative_and_pace_zero_are_never_fed() {
    let mut t = camp();
    assert!(!fed(&t, 0, INSIDE.0, INSIDE.1), "a world with no turn");
    t.creative = true;
    assert!(!fed(&t, PACE, INSIDE.0, INSIDE.1), "Creative");
}

#[test]
fn a_guest_is_fed_like_anyone() {
    // The question carries no body: a table with no member rows at all feeds whoever stands in it.
    let mut t = camp();
    t.places.get_mut(&key(0, 0)).unwrap().members.clear();
    assert!(t.places[&key(0, 0)].members.is_empty());
    assert!(fed(&t, PACE, INSIDE.0, INSIDE.1));
}

#[test]
fn food_fills_one_and_a_half_times_rounded_up() {
    for (value, fed_value) in [(1.0, 2.0), (2.0, 3.0), (3.0, 5.0), (4.0, 6.0), (5.0, 8.0), (2.5, 4.0), (8.0, 12.0), (0.0, 0.0)] {
        assert_eq!(food_worth(value, true), fed_value, "{value}");
        assert_eq!(food_worth(value, false), value, "{value} unfed");
    }
}

fn hungry() -> PlayerCombat {
    let mut c = PlayerCombat::new();
    c.hunger = 3;
    c.health = 5.0;
    c
}

#[test]
fn eating_in_a_camp_heals_and_feeds_more_and_poison_is_the_same() {
    let (mut a, mut b) = (hungry(), hungry());
    eat(&mut a, 5.0, 0, false);
    eat(&mut b, 5.0, 0, true);
    assert_eq!((a.hunger, a.health), (8, 10.0));
    assert_eq!((b.hunger, b.health), (11, 13.0), "ceil(5 * 1.5) = 8 of each");
    let (mut p, mut q) = (hungry(), hungry());
    eat(&mut p, 1.0, 40, false);
    eat(&mut q, 1.0, 40, true);
    assert_eq!((p.poison_ticks, q.poison_ticks), (40, 40), "poison is unchanged");
    // The capacity of both bars is unchanged: a big meal still stops at the top.
    let mut full = hungry();
    eat(&mut full, 20.0, 0, true);
    assert_eq!((full.hunger, full.health), (full.max_hunger, full.max_health));
}

#[test]
fn hunger_comes_half_as_often_and_never_below_zero_early() {
    assert_eq!((HUNGER_DRAIN_INTERVAL_TICKS, HUNGER_DRAIN_INTERVAL_FED_TICKS), (600, 1200));
    assert_eq!((HEALTH_REGEN_INTERVAL_TICKS, HEALTH_REGEN_INTERVAL_FED_TICKS), (80, 40));
    assert_eq!((hunger_drain_interval(false), hunger_drain_interval(true)), (600, 1200));
    assert_eq!((health_regen_interval(false), health_regen_interval(true)), (80, 40));
    let (mut a, mut b) = (PlayerCombat::new(), PlayerCombat::new());
    for _ in 0..1200 {
        a.tick(false);
        b.tick(true);
    }
    assert_eq!((a.hunger, b.hunger), (18, 19), "two drains against one in 1,200 ticks");
}

#[test]
fn healing_is_twice_as_fast_at_the_same_cost_of_one_hunger_point() {
    let (mut a, mut b) = (PlayerCombat::new(), PlayerCombat::new());
    a.health = 10.0;
    b.health = 10.0;
    for _ in 0..80 {
        a.tick(false);
        b.tick(true);
    }
    assert_eq!((a.health, a.hunger), (11.0, 19), "one pulse in 80 ticks, one hunger point");
    assert_eq!((b.health, b.hunger), (12.0, 18), "two pulses, each a hunger point");
}

#[test]
fn starvation_is_the_same_fed_or_not() {
    let (mut a, mut b) = (PlayerCombat::new(), PlayerCombat::new());
    for c in [&mut a, &mut b] {
        c.hunger = 0;
        c.health = 10.0;
    }
    for _ in 0..crate::combat::STARVATION_INTERVAL_TICKS {
        a.tick(false);
        b.tick(true);
    }
    assert_eq!((a.health, b.health), (9.0, 9.0));
}

#[test]
fn the_timers_are_not_reset_at_an_edge_so_a_long_timer_loses_a_point_at_once() {
    let mut c = PlayerCombat::new();
    c.hunger_drain_ticks = 700;
    c.tick(true);
    assert_eq!((c.hunger, c.hunger_drain_ticks), (20, 701), "fed: 701 is under 1,200");
    c.tick(false);
    assert_eq!(c.hunger, 19, "out of the place with more than 600 ticks on the timer: a point at once");
    assert_eq!(c.hunger_drain_ticks, 0);
    // The regen timer is kept the same way: 60 ticks fed, then 20 more unfed makes the 80.
    let mut r = PlayerCombat::new();
    r.health = 10.0;
    for _ in 0..30 {
        r.tick(true);
    }
    assert_eq!((r.health, r.regen_ticks), (10.0, 30));
    for _ in 0..10 {
        r.tick(true);
    }
    assert_eq!(r.health, 11.0, "the 40th fed tick heals");
}
