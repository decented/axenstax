//! Pure tests of Life, the scan slots, capacity, the land table and the asks.

use super::capacity::{self, Gaps};
use super::land::*;
use super::scan::{ease_life, spend_slots, TAU_DOWN, TAU_UP};
use super::state::*;
use super::step::{need_effs, strain2_of, supplies, take_day_mark, DayReads};
use super::tests::{key, table, Fake};

#[test]
fn life_reaches_its_aim_from_a_gap_of_one_permille() {
    // Up: the remainder carries, so a gap of 1 closes in exactly tau steps.
    let (mut life, mut rem) = (500u16, 0i16);
    for step in 1..=TAU_UP {
        (life, rem) = ease_life(life, rem, 501);
        assert_eq!(life, if step < TAU_UP { 500 } else { 501 }, "step {step}");
    }
    // Down: the slower constant.
    let (mut life, mut rem) = (500u16, 0i16);
    for step in 1..=TAU_DOWN {
        (life, rem) = ease_life(life, rem, 499);
        assert_eq!(life, if step < TAU_DOWN { 500 } else { 499 }, "step {step}");
    }
    // Any gap closes, never overshoots, and Life stays in 0 to 1,000.
    for (start, aim) in [(0u16, 1_000u32), (1_000, 0), (123, 124), (900, 3), (3, 900), (450, 449)] {
        let (mut life, mut rem) = (start, 0i16);
        for _ in 0..200_000 {
            let before = life;
            (life, rem) = ease_life(life, rem, aim);
            assert!(life <= 1_000);
            let (lo, hi) = (start.min(aim as u16), start.max(aim as u16));
            assert!((lo..=hi).contains(&life));
            assert!(if aim as u16 >= start { life >= before } else { life <= before });
            assert!(i32::from(rem).abs() < TAU_DOWN);
        }
        assert_eq!(u32::from(life), aim, "from {start} to {aim}");
    }
}

#[test]
fn life_rem_is_cleared_when_the_gap_changes_sign() {
    // Climbing: 359 carried towards the next permille.
    let (life, rem) = ease_life(500, 0, 501);
    assert_eq!((life, rem), (500, 1));
    let mut r = rem;
    let mut l = life;
    for _ in 0..100 {
        (l, r) = ease_life(l, r, 501);
    }
    assert_eq!((l, r), (500, 101));
    // The aim drops below Life: the up remainder is dropped first.
    let (l2, r2) = ease_life(l, r, 499);
    assert_eq!((l2, r2), (500, -1), "rem 101 is cleared, then acc = -1");
    // And the other way: a down remainder is dropped when the gap turns upward.
    let (l3, r3) = ease_life(500, -100, 501);
    assert_eq!((l3, r3), (500, 1));
    // The same sign keeps it.
    let (_, r4) = ease_life(500, 100, 501);
    assert_eq!(r4, 101);
    // A zero gap changes nothing and clears nothing.
    assert_eq!(ease_life(500, 77, 500), (500, 77));
}

#[test]
fn scan_slots_follow_the_saved_order_whether_or_not_a_column_is_loaded() {
    let mut t = table(&[(0, 0), (20, 0), (0, 20), (40, 40)]);
    let mut w = Fake::new();
    w.inactive.insert(key(0, 20));
    // Order: the lowest key above scan_after, past the highest the lowest; keys
    // sort by cx then cz, so (0,0) < (0,20) < (20,0) < (40,40); (0,20) is inactive.
    let v = spend_slots(&mut t, 3, &mut w);
    let who: Vec<_> = v.iter().map(|v| (v.key, v.index)).collect();
    assert_eq!(who, vec![(key(0, 0), 0), (key(20, 0), 0), (key(40, 40), 0)]);
    assert_eq!(t.scan_after, Some(key(40, 40)));
    let v = spend_slots(&mut t, 3, &mut w);
    let who: Vec<_> = v.iter().map(|v| (v.key, v.index)).collect();
    assert_eq!(who, vec![(key(0, 0), 1), (key(20, 0), 1), (key(40, 40), 1)], "past the highest key, back to the lowest");
    // An unloaded column spends its slot, keeps what it had and moves the cursor on.
    let cursor_col = key(0, 0).column_at(2).unwrap();
    w.unloaded.insert(cursor_col);
    let v = spend_slots(&mut t, 1, &mut w);
    assert_eq!((v[0].key, v[0].index, v[0].loaded), (key(0, 0), 2, false));
    assert!(!t.places[&key(0, 0)].columns[2].scanned());
    assert_eq!(t.places[&key(0, 0)].cursor, 3);
    // The order depends on saved state only: save, restore, and the same slots follow.
    let (mut back, _) = Places::from_saved(t.to_saved(1));
    let mut w2 = Fake::new();
    w2.inactive.insert(key(0, 20));
    w2.unloaded.insert(cursor_col);
    let a = spend_slots(&mut t, 6, &mut w);
    let b = spend_slots(&mut back, 6, &mut w2);
    assert_eq!(a, b);
    assert_eq!(t, back);
    // scan_after names a key that need not exist any more.
    t.scan_after = Some(key(1_000, 1_000));
    let v = spend_slots(&mut t, 1, &mut w);
    assert_eq!(v[0].key, key(0, 0));
}

#[test]
fn one_active_place_takes_all_three_slots_and_a_sweep_is_27_steps() {
    let mut t = table(&[(0, 0)]);
    let mut w = Fake::new();
    for step in 1..=27 {
        let v = spend_slots(&mut t, 3, &mut w);
        assert!(v.iter().all(|v| v.key == key(0, 0)));
        let p = &t.places[&key(0, 0)];
        assert_eq!(p.wrapped, step == 27, "the cursor first wraps on the 27th step");
        assert_eq!(p.life_known, step == 27);
    }
    let p = &t.places[&key(0, 0)];
    assert_eq!(p.cursor, 0);
    assert_eq!(p.scanned_columns(), 81);
    assert_eq!(u32::from(p.life), p.aim_mean().unwrap(), "Life is set to the aim directly at the first wrap");
    assert_eq!(p.land, Some(Land::Mixed));
    assert!(p.alive() && p.was_alive);
    // Nothing is unknown after that: the cursor goes round again.
    spend_slots(&mut t, 3, &mut w);
    assert_eq!(t.places[&key(0, 0)].cursor, 3);
}

#[test]
fn a_first_wrap_with_nothing_scanned_leaves_life_unknown_until_a_later_wrap() {
    let mut t = table(&[(0, 0)]);
    let mut w = Fake::new();
    w.unloaded = (0..81).map(|i| key(0, 0).column_at(i).unwrap()).collect();
    for _ in 0..27 {
        spend_slots(&mut t, 3, &mut w);
    }
    let p = &t.places[&key(0, 0)];
    assert!(p.wrapped && !p.life_known && p.land.is_some());
    w.unloaded.clear();
    for _ in 0..27 {
        spend_slots(&mut t, 3, &mut w);
    }
    assert!(t.places[&key(0, 0)].life_known);
}

#[test]
fn a_crop_count_past_255_is_saved_as_16_and_still_counts() {
    assert_eq!(capacity::saved_crop_count(0), 0);
    assert_eq!(capacity::saved_crop_count(15), 15);
    assert_eq!(capacity::saved_crop_count(16), 16);
    assert_eq!(capacity::saved_crop_count(300), 16);
    assert_eq!(capacity::saved_crop_count(u32::MAX), 16);
    let mut cols = [Column::UNSCANNED; FOOTPRINT_COLUMNS];
    cols[0].eco = 100;
    cols[0].crops[0] = capacity::saved_crop_count(300);
    assert_eq!(capacity::food(&cols, 0).crop_kinds, 1, "one huge field counts as its kind");
    // 15 is short; two columns of 8 reach 16 exactly as the true counts do.
    cols[0].crops[0] = 15;
    assert_eq!(capacity::food(&cols, 0).crop_kinds, 0);
    cols[0].crops[0] = 8;
    cols[1].crops[0] = 8;
    assert_eq!(capacity::food(&cols, 0).crop_kinds, 1);
}

#[test]
fn only_the_four_food_kinds_count_and_the_food_terms_cap() {
    let mut cols = [Column::UNSCANNED; FOOTPRINT_COLUMNS];
    cols[0].crops = [0, 0, 0, 0, 16, 16, 16, 16, 16, 16];
    assert_eq!(capacity::food(&cols, 0).capacity, 0, "papyrus, cotton, hemp and flowers are not food");
    cols[0].crops[..4].fill(16);
    cols[1].marks = MARK_KITCHEN | MARK_FEAST;
    let f = capacity::food(&cols, 9);
    assert_eq!((f.crop_kinds, f.capacity), (4, 8 + 3 + 2 + 2), "at most 15");
    let f = capacity::food(&cols, 2);
    assert_eq!(f.capacity, 8 + 2 + 2 + 2);
    // A mixed farm of three crops and two animals with a kitchen reaches 10; a Feast, 12.
    cols[0].crops[..4].copy_from_slice(&[16, 16, 16, 0]);
    cols[1].marks = MARK_KITCHEN;
    assert_eq!(capacity::food(&cols, 2).capacity, 10);
    cols[1].marks = MARK_KITCHEN | MARK_FEAST;
    assert_eq!(capacity::food(&cols, 2).capacity, 12);
    assert_eq!(capacity::food(&[], 0).capacity, 0);
}

#[test]
fn the_other_rungs_count_machines_with_their_caps() {
    assert_eq!(capacity::wood(2, 0b0000011), (4 + 2, 2));
    assert_eq!(capacity::wood(5, 0b1111111), (6 + 3, 3), "three mills and a grove term capped at 3");
    assert_eq!(capacity::wood(1, 0b0000001), (2 + 1, 1), "two mills over one wood count one species");
    assert_eq!(capacity::stone(9), 9);
    assert_eq!(capacity::iron(1), 3);
    assert_eq!(capacity::air(5), 6);
}

#[test]
fn at_tide_zero_one_crop_kind_alone_is_short_of_the_food_need_at_every_pace() {
    let mut cols = [Column::UNSCANNED; FOOTPRINT_COLUMNS];
    cols[0].crops[0] = 16;
    let one_kind = capacity::food(&cols, 0).capacity;
    assert_eq!(one_kind, 2);
    for pace in 1..=3 {
        for land in [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland), Some(Land::Mixed)] {
            let ne = need_effs(land, pace, 0)[0];
            assert!(u32::from(one_kind) < ne, "pace {pace} land {land:?}: need {ne}");
        }
    }
    // Food at its fullest (15) is enough on every land at Sprint and Steady
    // (Upland at Steady only with every term full) and waits for the tide at Saga.
    for pace in [1u8, 2] {
        for land in [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland)] {
            assert!(15 >= need_effs(land, pace, 0)[0], "pace {pace} land {land:?}");
        }
    }
    assert_eq!(need_effs(Some(Land::Upland), 2, 0)[0], 15);
    assert!(15 < need_effs(None, 3, 0)[0]);
}

#[test]
fn the_land_table_takes_the_first_matching_row() {
    let counts = |farm, wood, upland| LandCounts { farm, wood, upland };
    // Row 1 beats every other.
    assert_eq!(decide_land(true, Some(10), counts(81, 0, 0)), Land::Village);
    // Row 2 (a stripped place) beats the biome rows.
    assert_eq!(decide_land(false, Some(249), counts(81, 0, 0)), Land::Stripped);
    assert_eq!(decide_land(false, Some(250), counts(81, 0, 0)), Land::Farmland, "250 is not below 250");
    assert_eq!(decide_land(false, None, counts(81, 0, 0)), Land::Farmland, "no scanned column, no mean, not stripped");
    assert_eq!(decide_land(false, Some(500), counts(41, 40, 0)), Land::Farmland);
    assert_eq!(decide_land(false, Some(500), counts(40, 41, 0)), Land::Woodland);
    assert_eq!(decide_land(false, Some(500), counts(0, 40, 41)), Land::Upland);
    assert_eq!(decide_land(false, Some(500), counts(40, 40, 1)), Land::Mixed);
    assert_eq!(decide_land(false, Some(500), counts(0, 0, 0)), Land::Mixed);
    // Saved values are not row order.
    let codes: Vec<u8> = [Land::Farmland, Land::Woodland, Land::Upland, Land::Village, Land::Stripped, Land::Mixed]
        .iter()
        .map(|l| l.code())
        .collect();
    assert_eq!(codes, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(Land::from_code(255), Some(None));
    assert_eq!(Land::from_code(6), None);
    assert_eq!(Land::code_of(None), 255);
    // Weights in quarters, per rung; Iron and Air are 1.0 everywhere, and so is undecided.
    assert_eq!([Rung::Food, Rung::Wood, Rung::Stone].map(|r| land4(Some(Land::Farmland), r)), [3, 5, 4]);
    assert_eq!([Rung::Food, Rung::Wood, Rung::Stone].map(|r| land4(Some(Land::Woodland), r)), [4, 2, 5]);
    assert_eq!([Rung::Food, Rung::Wood, Rung::Stone].map(|r| land4(Some(Land::Upland), r)), [5, 4, 2]);
    for l in [None, Some(Land::Village), Some(Land::Stripped), Some(Land::Mixed)] {
        assert_eq!(Rung::ALL.map(|r| land4(l, r)), [4; 5]);
    }
    for l in [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland)] {
        assert_eq!([Rung::Iron, Rung::Air].map(|r| land4(l, r)), [4, 4]);
    }
}

#[test]
fn the_biome_groups_are_farm_wood_and_upland() {
    use crate::biome::Biome;
    assert_eq!(biome_group(Biome::Plains), Some(LandGroup::Farm));
    assert_eq!(biome_group(Biome::Savanna), Some(LandGroup::Farm));
    for b in [Biome::Forest, Biome::BirchForest, Biome::Taiga, Biome::Jungle] {
        assert_eq!(biome_group(b), Some(LandGroup::Wood));
    }
    assert_eq!(biome_group(Biome::Mountains), Some(LandGroup::Upland));
    for b in [Biome::Desert, Biome::Ocean, Biome::SnowyTundra, Biome::River, Biome::Beach] {
        assert_eq!(biome_group(b), None);
    }
}

fn all_missing() -> Gaps {
    Gaps { eco_mean_permille: 100, ..Gaps::default() }
}

fn rungs_with(plentiful: usize) -> [RungState; 5] {
    let mut r = [RungState::default(); 5];
    for s in r.iter_mut().take(plentiful) {
        *s = RungState { progress: FULL, plentiful: true };
    }
    r
}

#[test]
fn asks_put_life_first_then_the_current_rung_and_keep_three() {
    let need = [10u32; 5];
    let short = [0u32; 5];
    // Quiet with every Life gap and every Food gap: Life comes first, three kept.
    assert_eq!(asks(true, &all_missing(), &rungs_with(0), short, need), [1, 2, 3]);
    // A quiet place with a green mean and a shelf filled: the rest of the room goes to Food.
    let g = Gaps { eco_mean_permille: 500, shelf_filled: true, ..Gaps::default() };
    assert_eq!(asks(true, &g, &rungs_with(0), short, need), [2, 4, 5]);
    // Not quiet: only the current rung's, in id order.
    assert_eq!(asks(false, &all_missing(), &rungs_with(0), short, need), [4, 5, 6]);
    let g = Gaps { crop_kinds: 4, kitchen: true, animal_kinds: 3, ..Gaps::default() };
    assert_eq!(asks(false, &g, &rungs_with(0), short, need), [7, 0, 0], "only the gaps that remain");
    // A rung that can rise needs no ask.
    assert_eq!(asks(false, &all_missing(), &rungs_with(0), [10; 5], need), [0, 0, 0]);
    let mut s = short;
    s[0] = 9;
    assert_eq!(asks(false, &all_missing(), &rungs_with(0), s, need), [4, 5, 6]);
    // A Turning rung is the current rung too (not Plentiful).
    let mut r = rungs_with(0);
    r[0].progress = 700_000_000;
    assert_eq!(asks(false, &all_missing(), &r, short, need), [4, 5, 6]);
    // An alive place whose rungs are all Plentiful asks nothing.
    assert_eq!(asks(false, &all_missing(), &rungs_with(5), short, need), [0, 0, 0]);
    // Real counts: the recount's own Gaps.
    let cols = [Column::UNSCANNED; FOOTPRINT_COLUMNS];
    let (cap, gaps) = capacity::count(&cols, &Default::default());
    assert_eq!(cap, [0; 5]);
    assert_eq!(asks(false, &gaps, &rungs_with(0), short, need), [4, 5, 6]);
}

#[test]
fn no_ask_names_a_block_the_build_does_not_have() {
    // Every ask condition true, every rung in turn the current one, quiet and not.
    let g = Gaps { eco_mean_permille: 0, ..Gaps::default() };
    for quiet in [true, false] {
        for plentiful in 0..=5 {
            let given = asks(quiet, &g, &rungs_with(plentiful), [0; 5], [10; 5]);
            for id in given.into_iter().filter(|&id| id != 0) {
                assert!((1..=12).contains(&id), "ask {id} names a block that is not built yet");
            }
        }
    }
    // Wood, Stone, Iron and (from Tier 3 S8a) Air ask for their Works.
    assert_eq!(asks(false, &g, &rungs_with(1), [0; 5], [10; 5]), [8, 9, 0]);
    assert_eq!(asks(false, &g, &rungs_with(2), [0; 5], [10; 5]), [10, 0, 0]);
    assert_eq!(asks(false, &g, &rungs_with(3), [0; 5], [10; 5]), [11, 0, 0]);
    assert_eq!(asks(false, &g, &rungs_with(4), [0; 5], [10; 5]), [12, 0, 0]);
    assert_eq!(asks(false, &g, &rungs_with(5), [0; 5], [10; 5]), [0, 0, 0], "every rung Plentiful: no Works ask");
    assert_eq!(ASK_IN_BUILD.iter().filter(|b| **b).count(), 12, "every ask is in the build");
    // Ask 12 holds while fewer than two Gas Works work (T §4.7): the boundary.
    for (n, held) in [(0u8, true), (1, true), (2, false), (3, false)] {
        let mut working = [0u8; 5];
        working[super::state::Rung::Air.index()] = n;
        let gaps = Gaps { working, ..g };
        let want = if held { [12, 0, 0] } else { [0, 0, 0] };
        assert_eq!(asks(false, &gaps, &rungs_with(4), [0; 5], [10; 5]), want, "{n} working Gas Works");
    }
    // The need and the supply at tide zero feed the same decision.
    let ne = need_effs(None, 1, 0);
    let s = supplies(&[0; 5], &ne);
    assert_eq!(s, [0; 5]);
}

#[test]
fn a_place_that_grew_greener_adds_no_strain() {
    // The difference is previous minus new, signed: greener is negative, never a wrap.
    assert_eq!(strain2_of(false, false, 300, 500), 2);
    assert_eq!(strain2_of(false, false, 0, 1_000), 2);
    assert_eq!(strain2_of(false, false, 500, 351), 2, "a drop of 149 adds nothing");
    assert_eq!(strain2_of(false, false, 500, 350), 3, "a drop of exactly 150 adds 1");
    assert_eq!(strain2_of(true, true, 1_000, 0), 6, "capped at 6");
    assert_eq!(strain2_of(true, false, 0, 1_000), 4, "quiet adds 2 whatever the eco did");
    // Through the day mark on a real Place: eco_mark moves into eco_mark_prev first.
    let mut t = table(&[(0, 0)]);
    let p = t.places.get_mut(&key(0, 0)).unwrap();
    p.life_known = true;
    p.life = 600;
    let set_eco = |p: &mut Place, eco: u8| {
        p.columns = [Column { eco, aim: eco, crops: [0; 10], marks: 0 }; FOOTPRINT_COLUMNS];
    };
    let reads = DayReads::default();
    set_eco(p, 75);
    assert!(take_day_mark(p, 1, &reads));
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (0, 300, 2));
    set_eco(p, 125);
    assert!(take_day_mark(p, 2, &reads));
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (300, 500, 2), "grew greener: no strain");
    assert!(!take_day_mark(p, 2, &reads), "one mark a day");
    set_eco(p, 88);
    take_day_mark(p, 3, &reads);
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (500, 352, 2), "a drop of 148");
    set_eco(p, 87);
    take_day_mark(p, 4, &reads);
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (352, 348, 2), "a drop of 4");
    set_eco(p, 50);
    take_day_mark(p, 5, &reads);
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (348, 200, 2), "148 is not enough");
    set_eco(p, 10);
    take_day_mark(p, 6, &reads);
    assert_eq!((p.eco_mark_prev, p.eco_mark, p.strain2), (200, 40, 3), "a drop of 160 adds 1");
}
