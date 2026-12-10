//! Tier 3 S12b — the Station (Great Work id 2): its definition, and its gift, the junction. A world holds one
//! working Gate arch on its own footing; a place whose Station stands (and is alive) holds up to 4 more (2 for a
//! lesser Station), counted in line order among the arches inside that place (`gates::working_arches`).

use super::gate_join::build_arch;
use super::works_build::{alive, town};
use crate::authorship::AuthorKey;
use crate::block;
use crate::cart::{self, GateEntry};
use crate::gates::{self, Cell, Lamp, LineContacts};
use crate::places::state::PlaceKey;
use crate::works::def::{self, GiftKind, STATION};
use crate::works::raise::SIZE_LESSER;
use crate::works::state::{SavedWork, SIZE_FULL};
use crate::world::World;

const PLACE: PlaceKey = PlaceKey::new(0, 0);
const Y: i32 = 70;
/// The Station's stone, inside the place (its footprint is block columns -64..=79).
const STONE: Cell = (60, 80, 60);
/// Personas, one per line.
fn persona(n: u8) -> [u8; 32] {
    [0xD0 + n; 32]
}

/// Buffers of seven arches inside the place, 12 apart, run-ups along -z.
fn inside(i: i32) -> Cell {
    (-48 + 12 * i, Y, 40)
}

/// A buffer outside every place.
const OUTSIDE: Cell = (300, Y, 40);

/// A Town at `PLACE`, alive, with `n` arches inside it given lines in order (persona 0, 1, ...): their keystones.
fn junction_world(n: i32) -> (World, Vec<Cell>) {
    let mut w = World::new();
    w.pace = 2;
    town(&mut w, PLACE, &[AuthorKey::Local(0)]);
    alive(&mut w);
    let keys: Vec<Cell> = (0..n).map(|i| build_arch(&mut w, inside(i))).collect();
    for (i, k) in keys.iter().enumerate() {
        gates::set_line(&mut w, *k, persona(i as u8)).unwrap();
    }
    (w, keys)
}

/// Raise the Station in `PLACE` at `size` (its row finished, its stone standing).
fn raise_station(w: &mut World, size: u8) {
    w.set_block(STONE.0, STONE.1, STONE.2, block::WORK_STONE);
    let incarnation = w.places.places[&PLACE].incarnation;
    let mut row = SavedWork::chosen(STATION, PLACE, incarnation, STONE, 0, 0);
    row.stage = 2;
    row.finished_day = Some(9);
    row.size = size;
    row.raisings = vec![(9, size)];
    w.works.pick(row).expect("the row fits");
    crate::works::build::reindex(w);
}

fn working(w: &World) -> Vec<Cell> {
    gates::working_arches(w).into_iter().map(|(c, _)| c).collect()
}

#[test]
fn the_station_is_bundled_with_a_junction_gift_of_four_and_two() {
    let s = def::work(STATION).expect("the Station parses");
    assert_eq!(s.name, "The Station");
    let full = s.gift_full.as_ref().unwrap();
    let lesser = s.gift_lesser.as_ref().unwrap();
    assert_eq!((full.kind, full.extra_arches), (GiftKind::Junction, 4));
    assert_eq!((lesser.kind, lesser.extra_arches), (GiftKind::Junction, 2));
    for stage in &s.stages {
        if let Some(plan) = &stage.plan {
            assert!(def::stage_plan(plan).is_some(), "{plan}");
        }
    }
    assert!(def::fits_world(STATION, (0, 80, 0)));
}

/// B §5.1 — without a Station one arch works; a full Station lets the place run four more (five in all), a
/// lesser one two more; the rest stay dark, in line order.
#[test]
fn a_full_station_runs_four_more_arches_and_a_lesser_two() {
    let (mut w, keys) = junction_world(7);
    assert_eq!(working(&w), vec![keys[0]], "one line runs without a Station");
    let (mut l, _) = junction_world(7);
    raise_station(&mut l, SIZE_LESSER);
    assert_eq!(working(&l), keys[..3].to_vec(), "a lesser Station: two more");
    raise_station(&mut w, SIZE_FULL);
    assert_eq!(working(&w), keys[..5].to_vec(), "a full Station: four more");
    assert_eq!(gates::station_allowance(&w, PLACE), 4);
    // The first of them breaks: the next in line order takes its place.
    w.set_block(keys[1].0, keys[1].1, keys[1].2, block::AIR);
    assert_eq!(working(&w), vec![keys[0], keys[2], keys[3], keys[4], keys[5]]);
}

/// The gift holds while the Station stands and the place is alive: a quiet place or a lost stone puts the extra
/// arches out, and the world keeps its one line.
#[test]
fn a_quiet_place_or_a_lost_stone_puts_the_junction_out() {
    let (mut w, keys) = junction_world(3);
    raise_station(&mut w, SIZE_FULL);
    assert_eq!(working(&w).len(), 3);
    w.places.places.get_mut(&PLACE).unwrap().life = 0;
    assert_eq!(working(&w), vec![keys[0]], "a quiet place: one line");
    alive(&mut w);
    assert_eq!(working(&w).len(), 3);
    w.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert_eq!(working(&w), vec![keys[0]], "the stone is gone: one line");
}

/// The world's one line may stand anywhere; a Station's arches are those inside its own place, and an arch
/// outside it stays dark however many the gift allows.
#[test]
fn the_extra_arches_stand_inside_the_stations_place() {
    let mut w = World::new();
    w.pace = 2;
    town(&mut w, PLACE, &[AuthorKey::Local(0)]);
    alive(&mut w);
    let first = build_arch(&mut w, OUTSIDE);
    gates::set_line(&mut w, first, persona(9)).unwrap();
    let a = build_arch(&mut w, inside(0));
    gates::set_line(&mut w, a, persona(0)).unwrap();
    let far = build_arch(&mut w, (OUTSIDE.0 + 12, Y, 40));
    gates::set_line(&mut w, far, persona(8)).unwrap();
    raise_station(&mut w, SIZE_FULL);
    assert_eq!(working(&w), vec![first, a], "the world's line outside, and one more inside the place");
    assert!(!gates::is_working(&w, far), "outside the place: dark");
}

/// The Station's gift is a junction, not quiet nights: it gives its place no halo.
#[test]
fn a_station_gives_no_halo() {
    let (mut w, _) = junction_world(0);
    raise_station(&mut w, SIZE_FULL);
    assert_eq!(crate::places::boons::safe_at(&w.places, 6 * 16 + 8, 8), None, "two chunks past the edge: no halo");
}

/// D5, D6 — each working arch is lit for its own rider; a join arrives at the working arch that names the rider,
/// and a ride into any working arch naming them is their way home. A dark arch naming them is neither.
#[test]
fn each_working_arch_lights_and_admits_its_own_rider() {
    let (mut w, keys) = junction_world(4);
    raise_station(&mut w, SIZE_LESSER);
    let contacts = LineContacts::from_keys((0..4).map(persona).collect());
    let held: std::collections::BTreeSet<(i32, i32)> =
        keys.iter().map(|k| (k.0.div_euclid(16), k.2.div_euclid(16))).collect();
    let views = crate::gates_wire::views_for(&w, &held, Some(&persona(2)), &contacts, true, &[0; 32]);
    let lamp = |k: &Cell| Lamp::from_wire(views[k].lamp);
    assert_eq!(
        keys.iter().map(lamp).collect::<Vec<_>>(),
        vec![Lamp::Lit, Lamp::Lit, Lamp::LitForYou, Lamp::Dark],
        "three work (one line and a lesser Station's two); the third names the viewer"
    );
    assert_eq!(gates::line_for_rider(&w, Some(&persona(2)), &contacts), Some(keys[2]));
    assert!(gates::names_rider_at(&w, keys[2], Some(&persona(2)), &contacts));
    assert!(!gates::names_rider_at(&w, keys[1], Some(&persona(2)), &contacts), "another rider's arch");
    assert_eq!(gates::line_for_rider(&w, Some(&persona(3)), &contacts), None, "a dark arch admits nobody");
    assert!(!gates::names_rider_at(&w, keys[3], Some(&persona(3)), &contacts));
}

/// D11 — the cart trigger counts the run-up of whichever working arch a cart rides into, and a dark arch's run-up
/// counts for nothing.
#[test]
fn the_trigger_fires_at_each_working_arch() {
    let (mut w, keys) = junction_world(3);
    raise_station(&mut w, SIZE_LESSER);
    let mut ecs = hecs::World::new();
    let ride = |w: &mut World, ecs: &mut hecs::World, buffer: Cell| -> Vec<GateEntry> {
        let start = (buffer.0, buffer.1, buffer.2 - 16);
        let id = cart::spawn_cart(ecs, start);
        ecs.insert_one(id, crate::entity::Ridden).unwrap();
        assert_eq!(cart::dispatch_cart(ecs, w, start, glam::Vec3::Z), Some(id));
        let mut out = Vec::new();
        for _ in 0..400 {
            out.extend(cart::tick_carts(ecs, w));
        }
        out.into_iter().filter(|e| e.cart == id).collect()
    };
    for (i, k) in keys.iter().enumerate() {
        let got = ride(&mut w, &mut ecs, inside(i as i32));
        assert_eq!(got.iter().map(|e| e.keystone).collect::<Vec<_>>(), vec![*k], "arch {i} fires once");
    }
    let dark = build_arch(&mut w, inside(5));
    gates::set_line(&mut w, dark, persona(5)).unwrap();
    assert!(!gates::is_working(&w, dark));
    assert!(ride(&mut w, &mut ecs, inside(5)).is_empty(), "a dark arch fires nothing");
}

/// Review major 1 — two working arches whose run-ups lie either side of one Signal Lamp: the lamp block is drawn
/// once, for the first arch in line order, so it never shows two looks at once.
#[test]
fn a_lamp_shared_by_two_working_arches_is_drawn_once() {
    use crate::gate_lamp::{self, Look};
    let (mut w, keys) = junction_world(1);
    // A second arch two blocks east of the first, built by hand inside the first's cleared rig: it shares the
    // first's east post, and its run-up's first cell is beside the first arch's lamp too.
    let x = inside(0).0 + 2;
    for z in 24..=40 {
        w.set_block(x, Y, z, crate::rail::TRACK);
    }
    for dy in 0..=3 {
        w.set_block(x + 1, Y + dy, 40, block::STONE);
    }
    w.set_block(x, Y + 3, 40, block::GATE_ARCH);
    let second = (x, Y + 3, 40);
    gates::set_line(&mut w, second, persona(1)).unwrap();
    raise_station(&mut w, SIZE_FULL);
    assert_eq!(working(&w), vec![keys[0], second], "both work");
    let shared = gates::lamp_cells(&w, keys[0])[0];
    assert!(gates::lamp_cells(&w, second).contains(&shared), "the rig shares the lamp");
    let first = keys[0];
    let drawn = gate_lamp::own_world(&w, |k| Some(if k == first { Look::Green } else { Look::Red }));
    let on_shared: Vec<Look> = drawn.iter().filter(|(c, _)| *c == shared).map(|(_, l)| *l).collect();
    assert_eq!(on_shared, vec![Look::Green], "the shared lamp shows the first arch's look, once");
}
