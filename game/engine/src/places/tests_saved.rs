//! The saved layout (T §11.2) and the restore-equivalence test (T §11.1).

use super::saved::*;
use super::state::*;
use super::step::*;
use super::tests::{ctx, key, table, Fake};
use crate::authorship::AuthorKey;

const PACE: u8 = 1;
const KEYS: [(i32, i32); 3] = [(0, 0), (20, 0), (0, 20)];

/// The world as the test scripts it at a step: the same function of the step
/// number in both runs (a strip at step 700 and a looting at step 900).
fn script(w: &mut Fake, step: u64) {
    w.crop = 16;
    w.kitchen = true;
    w.feast = true;
    w.animals = 3;
    w.bias = if step >= 700 { 0 } else { 40 };
    w.looted = step >= 900;
    w.days = (step / 600) as u32;
}

fn run(places: &mut Places, w: &mut Fake, steps: std::ops::Range<u64>) {
    for i in steps {
        script(w, i);
        step_places(places, &ctx(PACE, 20 * (i + 1), true), w);
    }
}

fn round_trip(p: &Places) -> Places {
    let bytes = bincode::serialize(&p.to_saved(PACE)).unwrap();
    let (back, pace) = Places::from_saved(bincode::deserialize(&bytes).unwrap());
    assert_eq!(pace, PACE);
    back
}

#[test]
fn a_restored_place_state_steps_exactly_as_an_uninterrupted_one() {
    // Save mid-run through the saved form and bincode, on steps either side of a
    // recount (every 60 steps) and of the day mark (step 1,199 reaches tick 24,000).
    for save_at in [1u64, 10, 58, 59, 60, 61, 700, 1_198, 1_199, 1_200] {
        let mut a = table(&KEYS);
        let mut w = Fake::new();
        run(&mut a, &mut w, 0..save_at);
        let mut b = round_trip(&a);
        assert_eq!(a, b, "the restored table is the saved one, save at {save_at}");
        let mut wb = Fake::new();
        for i in save_at..save_at + 90 {
            run(&mut a, &mut w, i..i + 1);
            run(&mut b, &mut wb, i..i + 1);
            assert_eq!(a, b, "diverged at step {i} after a save at {save_at}");
        }
    }
    // The run does something: Life known, rungs moved, asks and day marks taken.
    let mut a = table(&KEYS);
    let mut w = Fake::new();
    run(&mut a, &mut w, 0..1_400);
    let p = &a.places[&key(0, 0)];
    assert!(p.life_known && p.alive() && p.was_alive);
    assert!(p.rungs[0].plentiful, "Food turned");
    assert_eq!(p.day_marked, 1);
    assert_eq!(p.counted_tick, Some(20 * 1_380 + 20));
    assert!(p.strain2 >= 3, "the looting at step 900 is read at the next mark");
    assert!(a.lived_ticks > 0 && a.scan_after.is_some());
}

#[test]
fn restoring_never_changes_the_scan_order_or_the_cursors() {
    let mut a = table(&KEYS);
    let mut w = Fake::new();
    run(&mut a, &mut w, 0..5);
    let b = round_trip(&a);
    assert_eq!(a.scan_after, b.scan_after);
    for k in KEYS {
        assert_eq!(a.places[&key(k.0, k.1)].cursor, b.places[&key(k.0, k.1)].cursor);
    }
}

fn sample_place() -> SavedPlace {
    let mut tbl = table(&[(7, -9)]);
    let p = tbl.places.get_mut(&key(7, -9)).unwrap();
    p.columns[3] = Column { eco: 11, aim: 12, crops: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10], marks: 3 };
    tbl.to_saved(2).places.remove(0)
}

#[test]
fn the_saved_types_have_the_field_order_of_the_spec() {
    // Exhaustive destructures: a field added, removed or renamed fails to compile.
    let SavedPlaces { pace: _, lived_ticks: _, next_incarnation: _, scan_after: _, places: _, machines: _, crews: _, shelf_days: _, lighters: _ } =
        table(&[]).to_saved(1);
    let SavedPlace {
        key: _, kind: _, incarnation: _, founder: _, hearth: _, removed_lived_day: _, land: _, life: _, life_rem: _,
        life_known: _, was_alive: _, cursor: _, wrapped: _, columns: _, rungs: _, capacity: _, counted_tick: _, asks: _,
        day_marked: _, eco_mark: _, eco_mark_prev: _, strain2: _, ballast15: _, members: _, next_seq: _, pending: _,
    } = sample_place();
    let SavedColumn { eco: _, aim: _, crops: _, marks: _ } = SavedColumn { eco: 0, aim: 0, crops: [0; 10], marks: 0 };
    let SavedRung { progress: _, plentiful: _ } = SavedRung { progress: 0, plentiful: false };
    let SavedMachine { cell: _, kind: _, last_output_tick: _, timer: _, grove: _ } =
        SavedMachine { cell: (0, 0, 0), kind: 0, last_output_tick: None, timer: 0, grove: 0 };
    let SavedShelfDay { cell: _, day: _, start_fill: _ } = SavedShelfDay { cell: (0, 0, 0), day: 0, start_fill: 0 };
    let SavedLighter { cell: _, key: _ } = SavedLighter { cell: (0, 0, 0), key: AuthorKey::Local(0) };
    let SavedMember { key: _, joined_seq: _, joined_lived_day: _, last_name: _ } =
        SavedMember { key: AuthorKey::Local(0), joined_seq: 0, joined_lived_day: 0, last_name: String::new() };
    let SavedPending { key: _, earned: _, welcomed: _, gave_day: _, gave_net: _, last_deed_lived_day: _, last_name: _ } =
        SavedPending { key: AuthorKey::Local(0), earned: 0, welcomed: false, gave_day: 0, gave_net: 0, last_deed_lived_day: 0, last_name: String::new() };
}

#[test]
fn the_saved_bytes_lay_the_fields_out_in_the_spec_order() {
    // A destructure proves the set; the encoding proves the order (bincode is positional).
    let col = SavedColumn { eco: 1, aim: 2, crops: [3, 4, 5, 6, 7, 8, 9, 10, 11, 12], marks: 13 };
    assert_eq!(bincode::serialize(&col).unwrap(), (1..=13).collect::<Vec<u8>>());
    let rung = SavedRung { progress: 0x0403_0201, plentiful: true };
    assert_eq!(bincode::serialize(&rung).unwrap(), vec![1, 2, 3, 4, 1]);
    let head = SavedPlaces {
        pace: 3,
        lived_ticks: 0x0807_0605_0403_0201,
        next_incarnation: 0x0d0c_0b0a,
        scan_after: Some((1, 2)),
        places: vec![],
        machines: vec![],
        crews: vec![],
        shelf_days: vec![],
        lighters: vec![],
    };
    let bytes = bincode::serialize(&head).unwrap();
    assert_eq!(&bytes[..13], &[3, 1, 2, 3, 4, 5, 6, 7, 8, 0x0a, 0x0b, 0x0c, 0x0d]);
    assert_eq!(&bytes[13..22], &[1, 1, 0, 0, 0, 2, 0, 0, 0], "scan_after: Some, then (i32, i32)");
    assert_eq!(bytes.len(), 13 + 9 + 5 * 8, "then five empty lists, a u64 length each");
    let mut p = sample_place();
    p.key = (-2, 5);
    p.kind = 2;
    p.incarnation = 0x0403_0201;
    p.founder = None;
    p.hearth = None;
    p.removed_lived_day = 0x0807_0605;
    p.land = 255;
    p.life = 0x0201;
    p.life_rem = -1;
    p.life_known = true;
    p.was_alive = true;
    p.cursor = 80;
    p.wrapped = true;
    let b = bincode::serialize(&p).unwrap();
    assert_eq!(&b[..8], &[0xfe, 0xff, 0xff, 0xff, 5, 0, 0, 0], "key first");
    assert_eq!(b[8], 2, "then kind");
    assert_eq!(&b[9..13], &[1, 2, 3, 4], "incarnation");
    assert_eq!(&b[13..15], &[0, 0], "founder None, hearth None");
    assert_eq!(&b[15..19], &[5, 6, 7, 8], "removed_lived_day");
    assert_eq!(b[19], 255, "land");
    assert_eq!(&b[20..22], &[1, 2], "life");
    assert_eq!(&b[22..24], &[0xff, 0xff], "life_rem");
    assert_eq!(&b[24..28], &[1, 1, 80, 1], "life_known, was_alive, cursor, wrapped");
    assert_eq!(&b[28..36], &[81, 0, 0, 0, 0, 0, 0, 0], "columns: a length-prefixed Vec of 81");
}

#[test]
fn a_saved_table_with_everything_in_it_round_trips() {
    let mut t = table(&[(0, 0), (30, 30)]);
    let mut w = Fake::new();
    run(&mut t, &mut w, 0..300);
    let p = t.places.get_mut(&key(0, 0)).unwrap();
    p.members.insert(
        AuthorKey::Npub("npub1abc".into()),
        Member { joined_seq: 4, joined_lived_day: 2, last_name: "Wren".into() },
    );
    p.pending.insert(
        AuthorKey::Local(1),
        Pending { earned: 2, welcomed: true, gave_day: 3, gave_net: -4, last_deed_lived_day: 5, last_name: "Ash".into(), seen: Default::default() },
    );
    p.founder = Some(AuthorKey::Npub("npub1xyz".into()));
    t.machines.insert((1, 2, 3), Machine { kind: 1, last_output_tick: Some(77), timer: 5, grove: 0b101 });
    t.crews.insert((9, 8, 7));
    t.shelf_days.insert((4, 5, 6), ShelfDay { day: 2, start_fill: 127 });
    t.lighters.insert((6, 5, 4), AuthorKey::Local(2));
    t.remove_place(key(30, 30), 9);
    assert_eq!(round_trip(&t), t);
}

#[test]
fn an_invalid_row_is_dropped_never_a_panic() {
    let good = sample_place();
    let mut saved = SavedPlaces {
        pace: 2,
        lived_ticks: 1,
        next_incarnation: 0,
        scan_after: None,
        places: vec![],
        machines: vec![],
        crews: vec![],
        shelf_days: vec![],
        lighters: vec![],
    };
    let bad = |f: &dyn Fn(&mut SavedPlace)| {
        let mut p = good.clone();
        p.key = (100, 100);
        f(&mut p);
        p
    };
    saved.places.push(good.clone());
    saved.places.push(bad(&|p| {
        p.columns.pop();
    }));
    saved.places.push(bad(&|p| p.columns.push(p.columns[0].clone())));
    saved.places.push(bad(&|p| p.kind = 3));
    saved.places.push(bad(&|p| p.land = 6));
    saved.places.push(bad(&|p| p.cursor = 81));
    saved.places.push(bad(&|p| p.life = 1_001));
    saved.places.push(bad(&|p| p.rungs[2].progress = FULL + 1));
    saved.places.push(bad(&|p| p.columns[5].crops[9] = 17));
    saved.places.push(bad(&|p| p.columns[5].eco = 251));
    saved.places.push(bad(&|p| p.strain2 = 7));
    saved.places.push(bad(&|p| p.ballast15 = 14));
    saved.places.push(bad(&|p| {
        p.members.push(SavedMember { key: AuthorKey::Local(0), joined_seq: 0, joined_lived_day: 0, last_name: "x".repeat(33) })
    }));
    saved.places.push(bad(&|p| p.life_rem = 360));
    saved.places.push(bad(&|p| p.life_rem = -2_400));
    saved.places.push(bad(&|p| p.asks = [13, 0, 0]));
    saved.places.push(bad(&|p| p.asks = [255, 0, 0]));
    saved.places.push(bad(&|p| p.eco_mark = 1_001));
    saved.places.push(bad(&|p| p.eco_mark_prev = 65_535));
    saved.places.push(good.clone()); // a second row for the first key
    saved.machines.push(SavedMachine { cell: (0, 0, 0), kind: 4, last_output_tick: None, timer: 0, grove: 0 });
    saved.shelf_days.push(SavedShelfDay { cell: (0, 0, 0), day: 0, start_fill: 128 });
    let (t, pace) = Places::from_saved(saved);
    assert_eq!(pace, 2);
    assert_eq!(t.places.len(), 1, "only the good row stands");
    assert!(t.places.contains_key(&key(7, -9)));
    assert!(t.machines.is_empty() && t.shelf_days.is_empty());
    assert_eq!(t.next_incarnation, 1, "a counter of 0 reads as the start");
    // Extreme keys neither wrap nor panic.
    let mut p = good;
    p.key = (i32::MAX, i32::MIN);
    let mut extreme = SavedPlaces { places: vec![p], ..Places::default().to_saved(1) };
    extreme.scan_after = Some((i32::MIN, i32::MAX));
    let (t, _) = Places::from_saved(extreme);
    assert!(t.places.contains_key(&key(i32::MAX, i32::MIN)));
    assert!(t.place_at_column(i32::MAX, i32::MIN).is_some());
    assert!(!t.overlaps_any(key(0, 0)));
}

#[test]
fn an_old_save_with_no_places_reads_as_an_empty_table() {
    let (t, pace) = Places::from_saved(Places::default().to_saved(0));
    assert_eq!((pace, t), (0, Places::default()));
}

#[test]
fn the_saved_tails_keep_their_order_in_the_bytes() {
    fn le32(n: u32) -> Vec<u8> {
        n.to_le_bytes().to_vec()
    }
    let local7 = [0, 0, 0, 0, 7];
    // SavedPlace after its columns: rungs, capacity, counted_tick, asks, the day
    // fields, members, next_seq, pending (same-typed neighbours get distinct values).
    let mut p = sample_place();
    p.founder = None;
    p.hearth = None;
    p.columns.clear();
    p.members.clear();
    p.pending.clear();
    for (i, r) in p.rungs.iter_mut().enumerate() {
        *r = SavedRung { progress: i as u32 + 1, plentiful: i % 2 == 0 };
    }
    p.capacity = [1, 2, 3, 4, 5];
    p.counted_tick = Some(0x0807_0605_0403_0201);
    p.asks = [9, 10, 11];
    p.day_marked = 0x11;
    p.eco_mark = 0x22;
    p.eco_mark_prev = 0x33;
    p.strain2 = 4;
    p.ballast15 = 20;
    p.next_seq = 0x44;
    let b = bincode::serialize(&p).unwrap();
    let mut want: Vec<u8> = vec![];
    for i in 0..5u32 {
        want.extend(le32(i + 1));
        want.push(u8::from(i % 2 == 0));
    }
    for n in 1..=5u16 {
        want.extend(n.to_le_bytes());
    }
    want.extend([1, 1, 2, 3, 4, 5, 6, 7, 8]);
    want.extend([9, 10, 11]);
    want.extend(le32(0x11));
    want.extend([0x22, 0, 0x33, 0]);
    want.extend([4, 20]);
    want.extend([0; 8]);
    want.extend(le32(0x44));
    want.extend([0; 8]);
    assert_eq!(&b[36..], &want[..], "from the end of the columns on");
    // SavedMember.
    let m = SavedMember { key: AuthorKey::Local(7), joined_seq: 1, joined_lived_day: 2, last_name: "ab".into() };
    let mut want = local7.to_vec();
    want.extend(le32(1));
    want.extend(le32(2));
    want.extend([2, 0, 0, 0, 0, 0, 0, 0, b'a', b'b']);
    assert_eq!(bincode::serialize(&m).unwrap(), want);
    // SavedPending.
    let q = SavedPending {
        key: AuthorKey::Local(7),
        earned: 3,
        welcomed: true,
        gave_day: 4,
        gave_net: -2,
        last_deed_lived_day: 5,
        last_name: String::new(),
    };
    let mut want = local7.to_vec();
    want.extend([3, 1]);
    want.extend(le32(4));
    want.extend((-2i32).to_le_bytes());
    want.extend(le32(5));
    want.extend([0; 8]);
    assert_eq!(bincode::serialize(&q).unwrap(), want);
    // SavedMachine, SavedShelfDay, SavedLighter.
    let cell: Vec<u8> = [1i32, 2, 3].iter().flat_map(|n| n.to_le_bytes()).collect();
    let mach = SavedMachine { cell: (1, 2, 3), kind: 2, last_output_tick: Some(9), timer: 6, grove: 7 };
    let mut want = cell.clone();
    want.extend([2, 1, 9, 0, 0, 0, 0, 0, 0, 0]);
    want.extend(le32(6));
    want.push(7);
    assert_eq!(bincode::serialize(&mach).unwrap(), want);
    let day = SavedShelfDay { cell: (1, 2, 3), day: 4, start_fill: 5 };
    let mut want = cell.clone();
    want.extend(le32(4));
    want.push(5);
    assert_eq!(bincode::serialize(&day).unwrap(), want);
    let l = SavedLighter { cell: (1, 2, 3), key: AuthorKey::Local(7) };
    let mut want = cell;
    want.extend(local7);
    assert_eq!(bincode::serialize(&l).unwrap(), want);
}

fn at(cx: i32, cz: i32) -> SavedPlace {
    SavedPlace { key: (cx, cz), ..sample_place() }
}

fn saved_with(places: Vec<SavedPlace>) -> SavedPlaces {
    SavedPlaces { places, ..Places::default().to_saved(1) }
}

#[test]
fn a_life_remainder_the_ease_cannot_leave_is_dropped() {
    // Going up the remainder is below 360, going down it is above -2,400 (T 3.4).
    let with = |rem: i16| {
        let mut p = at(0, 0);
        p.life_rem = rem;
        Places::from_saved(saved_with(vec![p])).0.places.len()
    };
    assert_eq!((with(359), with(-2_399), with(0)), (1, 1, 1));
    assert_eq!((with(360), with(2_399), with(-2_400), with(i16::MAX), with(i16::MIN)), (0, 0, 0, 0, 0));
    // The input of the review: life 500, rem 2,399 would ease past its aim.
    let mut p = at(0, 0);
    (p.life, p.life_rem, p.life_known) = (500, 2_399, true);
    assert!(Places::from_saved(saved_with(vec![p])).0.places.is_empty());
}

#[test]
fn a_row_over_an_accepted_footprint_is_dropped_and_the_earlier_key_wins() {
    let (t, _) = Places::from_saved(saved_with(vec![at(0, 0), at(1, 0), at(8, 8), at(9, 0), at(0, 9), at(9, 9)]));
    let kept: Vec<_> = t.places.keys().map(|k| k.to_tuple()).collect();
    assert_eq!(kept, vec![(0, 0), (0, 9), (9, 0), (9, 9)], "(1,0) and (8,8) overlap (0,0); 9 apart does not");
    // Rows out of key order: still the earlier key (the lower one) that stands.
    let (t, _) = Places::from_saved(saved_with(vec![at(1, 0), at(0, 0)]));
    assert_eq!(t.places.keys().map(|k| k.to_tuple()).collect::<Vec<_>>(), vec![(0, 0)]);
    // A Removed Place still holds its footprint, and loses to an earlier key like any.
    let mut removed = at(0, 0);
    removed.kind = PlaceKind::Removed.code();
    let (t, _) = Places::from_saved(saved_with(vec![removed.clone(), at(1, 0)]));
    assert_eq!(t.places.len(), 1);
    assert!(t.places[&key(0, 0)].removed());
    let (t, _) = Places::from_saved(saved_with(vec![at(-1, 0), removed]));
    assert_eq!(t.places.len(), 1, "a removed row over an accepted Place is dropped");
    assert!(!t.places[&key(-1, 0)].removed());
}

#[test]
fn a_table_past_max_places_drops_the_rest_and_removed_places_count() {
    let rows: Vec<SavedPlace> = (0..MAX_PLACES as i32 + 1)
        .map(|i| {
            let mut p = at(9 * i, 0);
            if i % 2 == 1 {
                p.kind = PlaceKind::Removed.code();
            }
            p
        })
        .collect();
    let (t, _) = Places::from_saved(saved_with(rows));
    assert_eq!(t.places.len(), MAX_PLACES);
    assert!(t.places.contains_key(&key(9 * (MAX_PLACES as i32 - 1), 0)), "the earlier keys stand");
    assert!(!t.places.contains_key(&key(9 * MAX_PLACES as i32, 0)), "the 1,025th is dropped");
    assert_eq!(t.places.values().filter(|p| p.removed()).count(), MAX_PLACES / 2);
}

#[test]
fn an_ask_outside_the_list_or_a_mark_above_1000_drops_the_row() {
    let with = |f: &dyn Fn(&mut SavedPlace)| {
        let mut p = at(0, 0);
        f(&mut p);
        Places::from_saved(saved_with(vec![p])).0.places.len()
    };
    assert_eq!(with(&|p| p.asks = [12, 0, 1]), 1, "ids 0 to 12 are the list, built or not");
    assert_eq!(with(&|p| p.eco_mark = 1_000), 1);
    assert_eq!(with(&|p| p.eco_mark_prev = 1_000), 1);
    assert_eq!(with(&|p| p.asks = [0, 13, 0]), 0);
    assert_eq!(with(&|p| p.asks = [255, 0, 0]), 0);
    assert_eq!(with(&|p| p.eco_mark = 65_535), 0);
    assert_eq!(with(&|p| p.eco_mark_prev = 1_001), 0);
}

#[test]
fn a_duplicate_nested_row_is_dropped_and_the_first_stands() {
    let a = AuthorKey::Local(1);
    let b = AuthorKey::Local(2);
    let member = |key: &AuthorKey, day: u32| SavedMember { key: key.clone(), joined_seq: 0, joined_lived_day: day, last_name: String::new() };
    let pending = |key: &AuthorKey, earned: u8| SavedPending {
        key: key.clone(),
        earned,
        welcomed: false,
        gave_day: 0,
        gave_net: 0,
        last_deed_lived_day: 0,
        last_name: String::new(),
    };
    let mut p = at(0, 0);
    p.members = vec![member(&a, 1), member(&a, 2), member(&b, 3)];
    p.pending = vec![pending(&a, 1), pending(&a, 2), pending(&b, 3)];
    let mut saved = saved_with(vec![p]);
    let cell = (4, 5, 6);
    saved.lighters = vec![SavedLighter { cell, key: a.clone() }, SavedLighter { cell, key: b.clone() }];
    saved.crews = vec![(1, 2, 3), (1, 2, 3), (4, 5, 6)];
    let (t, _) = Places::from_saved(saved);
    let place = &t.places[&key(0, 0)];
    assert_eq!(place.members.len(), 2);
    assert_eq!(place.members[&a].joined_lived_day, 1, "the first row stands");
    assert_eq!(place.pending.len(), 2);
    assert_eq!(place.pending[&a].earned, 1);
    assert_eq!(t.lighters.len(), 1);
    assert_eq!(t.lighters[&cell], a);
    assert_eq!(t.crews.len(), 2);
}
