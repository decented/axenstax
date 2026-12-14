//! Pure tests of placing and breaking a Hearth, the standing key and village Places
//! (Tier 3 spec §3.1, §3.2, §7.5).

use super::hearth::*;
use super::standing::*;
use super::state::*;
use super::village::*;
use crate::authorship::AuthorKey;

const ME: AuthorKey = AuthorKey::Local(0);

fn npub(n: &str) -> AuthorKey {
    AuthorKey::Npub(n.to_string())
}

/// A Hearth put down in a world with no pace says once that it is only a block, until the world changes. No other
/// block, and no world with a pace, says anything.
#[test]
fn a_hearth_in_a_world_with_no_pace_says_so_once() {
    use crate::block::{CAMPFIRE, HEARTH};
    let mut told = false;
    assert_eq!(no_pace_line(CAMPFIRE, 0, &mut told), None);
    assert_eq!(no_pace_line(HEARTH, 2, &mut told), None);
    assert!(!told);
    assert_eq!(judge_placement(&Places::default(), 0, cell_in(0, 0), Some(&ME), 1, false), Ok(None), "an ordinary block");
    assert_eq!(no_pace_line(HEARTH, 0, &mut told), Some(TOAST_NO_PACE));
    assert_eq!(no_pace_line(HEARTH, 0, &mut told), None, "told already");
    let mut windows = crate::works_game::WorksWindows { told_no_pace: told, ..Default::default() };
    windows.new_visit();
    assert!(!windows.told_no_pace, "another world is told again");
}

/// A Hearth cell in chunk column `(cx, cz)`.
fn cell_in(cx: i32, cz: i32) -> Cell {
    (cx * 16 + 3, 64, cz * 16 + 5)
}

/// A table with one founded Place at column `(cx, cz)`, founded by `ME` on lived day 1.
fn founded(cx: i32, cz: i32) -> Places {
    let mut t = Places::default();
    t.found_hearth(PlaceKey::new(cx, cz), Some(ME), cell_in(cx, cz), 1).unwrap();
    t
}

fn plentiful(place: &mut Place, rungs: usize) {
    for r in place.rungs.iter_mut().take(rungs) {
        r.progress = FULL;
        r.plentiful = true;
    }
}

#[test]
fn a_standing_key_is_the_seat_or_the_verified_npub_and_a_keyless_joiner_has_none() {
    assert_eq!(standing_key(Body::Seat(0)), Some(AuthorKey::Local(0)));
    assert_eq!(standing_key(Body::Seat(3)), Some(AuthorKey::Local(3)));
    assert_eq!(standing_key(Body::Joiner { npub: Some("npub1abc") }), Some(npub("npub1abc")));
    assert_eq!(standing_key(Body::Joiner { npub: None }), None);
    assert_eq!(standing_key(Body::Joiner { npub: Some("") }), None);
}

#[test]
fn placing_a_hearth_founds_a_place_with_the_next_incarnation_and_the_founder_as_its_first_member() {
    let mut t = Places::default();
    let cell = cell_in(5, -3);
    let j = judge_placement(&t, 2, cell, Some(&ME), 4, t.creative).unwrap();
    assert_eq!(j, Some(Placement::Found(PlaceKey::new(5, -3))));
    assert!(apply_placement(&mut t, j.unwrap(), cell, Some(&ME), 4, false));
    let p = &t.places[&PlaceKey::new(5, -3)];
    assert_eq!((p.kind, p.incarnation, p.hearth, p.founder.clone()), (PlaceKind::Hearth, 1, Some(cell), Some(ME)));
    assert_eq!(p.members[&ME].joined_lived_day, 4, "a member from that moment, on the world's lived day");
    assert_eq!(t.next_incarnation, 2);
    // The next founding takes the next incarnation.
    let far = cell_in(40, 40);
    let j = judge_placement(&t, 2, far, Some(&AuthorKey::Local(1)), 4, t.creative).unwrap().unwrap();
    assert!(apply_placement(&mut t, j, far, Some(&AuthorKey::Local(1)), 4, false));
    assert_eq!(t.places[&PlaceKey::new(40, 40)].incarnation, 2);
}

#[test]
fn in_a_world_with_no_pace_a_hearth_is_an_ordinary_block() {
    let t = Places::default();
    assert_eq!(judge_placement(&t, 0, cell_in(0, 0), Some(&ME), 1, t.creative), Ok(None));
    assert_eq!(judge_placement(&t, 0, cell_in(0, 0), None, 1, t.creative), Ok(None), "no key needed to place a block");
}

#[test]
fn two_hearths_cannot_claim_the_same_land() {
    let t = founded(0, 0);
    // The same column, and any column within eight of it, overlap: "This land is claimed."
    for (cx, cz) in [(0, 0), (8, 8), (-8, 3), (4, -8)] {
        assert_eq!(judge_placement(&t, 2, cell_in(cx, cz), Some(&ME), 1, t.creative), Err(Refusal::Claimed), "({cx}, {cz})");
    }
    // Nine away is free.
    assert!(matches!(judge_placement(&t, 2, cell_in(9, 0), Some(&ME), 1, t.creative), Ok(Some(Placement::Found(_)))));
    assert!(Refusal::Claimed.toast().contains("144 blocks"));
    assert!(Refusal::Claimed.is_claim() && Refusal::Full.is_claim() && Refusal::HasHearth.is_claim());
    assert!(!Refusal::NoKey.is_claim() && !Refusal::Guest.is_claim());
}

#[test]
fn a_removed_place_keeps_its_footprint_until_it_is_forgotten() {
    let mut t = founded(0, 0);
    assert!(t.remove_place(PlaceKey::new(0, 0), 2));
    // Another Hearth overlapping a removed Place is refused as claimed.
    assert_eq!(judge_placement(&t, 2, cell_in(3, 3), Some(&ME), 3, t.creative), Err(Refusal::Claimed));
    // Past its three lived days (and outside Creative) it no longer holds the land, even before a step forgets it.
    assert!(matches!(judge_placement(&t, 2, cell_in(3, 3), Some(&ME), 5, t.creative), Ok(Some(Placement::Found(_)))));
    // In Creative the system is frozen: it still holds.
    t.creative = true;
    assert_eq!(judge_placement(&t, 2, cell_in(3, 3), Some(&ME), 50, t.creative), Err(Refusal::Claimed));
}

#[test]
fn a_full_world_refuses_a_new_hearth_but_not_a_restore_or_a_village_hearth() {
    let mut t = Places::default();
    // 32 x 32 Places nine columns apart fill the table exactly.
    for i in 0..32 {
        for k in 0..32 {
            let key = PlaceKey::new(i * 9, k * 9);
            t.places.insert(key, Place::new(key, PlaceKind::Village, 1));
        }
    }
    assert_eq!(t.places.len(), MAX_PLACES);
    assert_eq!(judge_placement(&t, 2, cell_in(1000, 1000), Some(&ME), 1, t.creative), Err(Refusal::Full));
    assert_eq!(Refusal::Full.toast(), "This world can't hold another place.");
    // A Removed Place at MAX_PLACES restores, even so.
    let key = PlaceKey::new(0, 0);
    t.places.get_mut(&key).unwrap().kind = PlaceKind::Removed;
    assert_eq!(judge_placement(&t, 2, cell_in(0, 0), Some(&ME), 1, t.creative), Ok(Some(Placement::Restore(key))));
    // And a village with no hearth takes one.
    let v = PlaceKey::new(9, 9);
    assert_eq!(judge_placement(&t, 2, cell_in(9, 9), Some(&ME), 1, t.creative), Ok(Some(Placement::Village(v))));
}

#[test]
fn a_spent_incarnation_counter_refuses_a_new_hearth() {
    let mut t = Places::default();
    t.next_incarnation = u32::MAX;
    assert_eq!(judge_placement(&t, 2, cell_in(0, 0), Some(&ME), 1, t.creative), Err(Refusal::Full));
}

#[test]
fn restoring_a_place_takes_no_new_incarnation_and_keeps_everything_and_gives_the_placer_nothing() {
    let mut t = founded(0, 0);
    let key = PlaceKey::new(0, 0);
    {
        let p = t.places.get_mut(&key).unwrap();
        p.members.insert(npub("npub1member"), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
        p.pending.insert(npub("npub1pending"), Pending { earned: 1, welcomed: false, gave_day: 0, gave_net: 0, last_deed_lived_day: 1, last_name: String::new(), seen: Default::default() });
        plentiful(p, 2);
    }
    let before = t.places[&key].clone();
    assert!(t.remove_place(key, 3));
    let next = t.next_incarnation;
    // Someone else, with a key, places a Hearth on the same column, anywhere in it, on lived day 4.
    let stranger = npub("npub1stranger");
    let cell = (5, 70, 9);
    let j = judge_placement(&t, 2, cell, Some(&stranger), 4, t.creative).unwrap().unwrap();
    assert_eq!(j, Placement::Restore(key));
    assert!(apply_placement(&mut t, j, cell, Some(&stranger), 4, false));
    let p = &t.places[&key];
    assert_eq!((p.kind, p.incarnation, p.hearth), (PlaceKind::Hearth, before.incarnation, Some(cell)));
    assert_eq!((&p.founder, &p.members, &p.pending, &p.rungs), (&before.founder, &before.members, &before.pending, &before.rungs));
    assert!(!p.members.contains_key(&stranger), "whoever places it gains no standing");
    assert_eq!(t.next_incarnation, next, "no new incarnation");
}

#[test]
fn a_founding_or_a_restore_needs_a_standing_key_but_a_village_hearth_does_not() {
    let mut t = founded(0, 0);
    // Step 3 (a founding) refused without a key, whatever else is true.
    assert_eq!(judge_placement(&t, 2, cell_in(30, 30), None, 1, t.creative), Err(Refusal::NoKey));
    assert_eq!(Refusal::NoKey.toast(), "Sign in to found a place.");
    // Step 1 (a restore) too.
    t.remove_place(PlaceKey::new(0, 0), 1);
    assert_eq!(judge_placement(&t, 2, cell_in(0, 0), None, 1, t.creative), Err(Refusal::NoKey));
    // Step 2: a village's hearth, with no key.
    let v = PlaceKey::new(20, 20);
    t.places.insert(v, Place::new(v, PlaceKind::Village, 5));
    assert_eq!(judge_placement(&t, 2, cell_in(22, 18), None, 1, t.creative), Ok(Some(Placement::Village(v))));
}

#[test]
fn a_hearth_inside_a_village_place_becomes_its_hearth_or_is_refused() {
    let mut t = Places::default();
    let v = PlaceKey::new(0, 0);
    t.places.insert(v, Place::new(v, PlaceKind::Village, 1));
    let cell = cell_in(-3, 2);
    let j = judge_placement(&t, 2, cell, Some(&ME), 1, t.creative).unwrap().unwrap();
    assert_eq!(j, Placement::Village(v));
    assert!(apply_placement(&mut t, j, cell, Some(&ME), 1, false));
    assert_eq!(t.places[&v].hearth, Some(cell));
    assert!(t.places[&v].members.is_empty() && t.places[&v].founder.is_none(), "it gives no standing");
    assert_eq!(t.next_incarnation, 1, "it takes no capacity or incarnation");
    // A second one is refused: "This place has a hearth."
    assert_eq!(judge_placement(&t, 2, cell_in(1, 1), Some(&ME), 1, t.creative), Err(Refusal::HasHearth));
    assert_eq!(Refusal::HasHearth.toast(), "This place has a hearth.");
    // A Hearth whose footprint only overlaps the village (its column outside it) is refused as claimed.
    assert_eq!(judge_placement(&t, 2, cell_in(5, 0), Some(&ME), 1, t.creative), Err(Refusal::VillageOverlap));
    assert_eq!(judge_placement(&t, 2, cell_in(4, -4), Some(&ME), 1, t.creative), Err(Refusal::HasHearth), "the far corner is still inside");
}

#[test]
fn the_founder_may_break_the_hearth_of_a_wild_place() {
    let t = founded(0, 0);
    let cell = cell_in(0, 0);
    assert_eq!(judge_break(&t, cell, Some(&ME), 1, false), Ok(Break::Allowed(PlaceKey::new(0, 0))));
}

#[test]
fn a_member_may_break_it_only_after_three_lived_days_and_a_guest_never() {
    let mut t = founded(0, 0);
    let cell = cell_in(0, 0);
    let m = npub("npub1m");
    t.places.get_mut(&PlaceKey::new(0, 0)).unwrap().members.insert(m.clone(), Member { joined_seq: 1, joined_lived_day: 5, last_name: String::new() });
    // Under three lived days: "Not yet."
    for day in [5, 6, 7] {
        assert_eq!(judge_break(&t, cell, Some(&m), day, false), Err(Refusal::NotYet), "day {day}");
    }
    assert_eq!(Refusal::NotYet.toast(), "Not yet. New people of a place wait three days.");
    // Three lived days or more.
    for day in [8, 9, 100] {
        assert_eq!(judge_break(&t, cell, Some(&m), day, false), Ok(Break::Allowed(PlaceKey::new(0, 0))), "day {day}");
    }
    // A guest with a key, and one with none.
    assert_eq!(judge_break(&t, cell, Some(&npub("npub1g")), 99, false), Err(Refusal::Guest));
    assert_eq!(judge_break(&t, cell, None, 99, false), Err(Refusal::Guest));
    assert_eq!(Refusal::Guest.toast(), "Only people of this place can change that.");
    assert!(!Refusal::NotYet.is_claim() && !Refusal::Belongs.is_claim());
}

#[test]
fn a_hamlet_or_above_refuses_everyone_including_its_founder() {
    let mut t = founded(0, 0);
    let cell = cell_in(0, 0);
    let key = PlaceKey::new(0, 0);
    plentiful(t.places.get_mut(&key).unwrap(), 2);
    assert_eq!(t.places[&key].stage(), Stage::Camp);
    assert!(judge_break(&t, cell, Some(&ME), 50, false).is_ok(), "a Camp may still be broken");
    plentiful(t.places.get_mut(&key).unwrap(), 3);
    assert_eq!(t.places[&key].stage(), Stage::Hamlet);
    assert_eq!(judge_break(&t, cell, Some(&ME), 50, false), Err(Refusal::Belongs));
    assert_eq!(judge_break(&t, cell, Some(&npub("npub1g")), 50, false), Err(Refusal::Belongs));
    assert_eq!(Refusal::Belongs.toast(), "This hearth belongs to the place now.");
    // Creative bypasses it all.
    assert_eq!(judge_break(&t, cell, None, 50, true), Ok(Break::Allowed(key)));
}

#[test]
fn a_hearth_no_standing_place_names_is_an_ordinary_block() {
    let mut t = founded(0, 0);
    // Another Hearth block in the same place, a Hearth in a world with no Place at all, and a removed Place's old cell.
    assert_eq!(judge_break(&t, (7, 64, 7), None, 1, false), Ok(Break::Ordinary));
    assert_eq!(judge_break(&Places::default(), cell_in(0, 0), None, 1, false), Ok(Break::Ordinary));
    t.remove_place(PlaceKey::new(0, 0), 1);
    assert_eq!(judge_break(&t, cell_in(0, 0), None, 1, false), Ok(Break::Ordinary), "a Removed Place names no Hearth");
}

#[test]
fn a_hearth_gone_removes_a_founded_place_and_clears_a_villages_hearth() {
    let mut t = founded(0, 0);
    let v = PlaceKey::new(30, 30);
    t.places.insert(v, Place::new(v, PlaceKind::Village, 9));
    let vcell = cell_in(31, 29);
    assert!(apply_placement(&mut t, Placement::Village(v), vcell, None, 1, false));
    assert_eq!(t.hearth_cleared(cell_in(0, 0), 7), Some(PlaceKey::new(0, 0)));
    let p = &t.places[&PlaceKey::new(0, 0)];
    assert_eq!((p.kind, p.removed_lived_day, p.hearth), (PlaceKind::Removed, 7, None));
    assert_eq!(t.hearth_cleared(cell_in(0, 0), 8), None, "idempotent");
    assert_eq!(t.hearth_cleared(vcell, 7), Some(v));
    assert_eq!((t.places[&v].kind, t.places[&v].hearth), (PlaceKind::Village, None), "the village stays");
    // A cell no Place names changes nothing.
    assert_eq!(t.hearth_cleared((1, 1, 1), 7), None);
}

#[test]
fn villages_become_places_in_sorted_order_below_max_places_and_never_over_another_place() {
    let mut t = founded(9, 0);
    let anchors = [PlaceKey::new(-30, 0), PlaceKey::new(0, 0), PlaceKey::new(2, 5), PlaceKey::new(50, 50)];
    // (0, 0) overlaps the founded Place at (9, 0)? Nine columns apart: it does not. (2, 5) overlaps (0, 0), made before it.
    let made = make_village_places(&mut t, 2, &anchors);
    assert_eq!(made, 3);
    assert_eq!(t.places[&PlaceKey::new(-30, 0)].kind, PlaceKind::Village);
    assert!(!t.places.contains_key(&PlaceKey::new(2, 5)), "the earlier Place stands");
    // Incarnations follow the order made; the founding took 1.
    assert_eq!(t.places[&PlaceKey::new(-30, 0)].incarnation, 2);
    assert_eq!(t.places[&PlaceKey::new(0, 0)].incarnation, 3);
    assert_eq!(t.places[&PlaceKey::new(50, 50)].incarnation, 4);
    // Again: nothing more, and nothing changes.
    assert_eq!(make_village_places(&mut t, 2, &anchors), 0);
    assert_eq!(t.next_incarnation, 5);
    // A village whose blocker is forgotten becomes a Place on a later call.
    assert!(t.places.remove(&PlaceKey::new(0, 0)).is_some());
    assert_eq!(make_village_places(&mut t, 2, &anchors), 1);
    assert!(t.places.contains_key(&PlaceKey::new(0, 0)) || t.places.contains_key(&PlaceKey::new(2, 5)));
    // A pace of 0 makes none.
    assert_eq!(make_village_places(&mut Places::default(), 0, &anchors), 0);
}

#[test]
fn no_village_becomes_a_place_at_max_places() {
    let mut t = Places::default();
    for i in 0..32 {
        for k in 0..32 {
            let key = PlaceKey::new(i * 9, k * 9);
            t.places.insert(key, Place::new(key, PlaceKind::Village, 1));
        }
    }
    assert_eq!(make_village_places(&mut t, 2, &[PlaceKey::new(5000, 5000)]), 0);
    assert_eq!(t.places.len(), MAX_PLACES);
}

#[test]
fn a_village_anchor_is_keyed_by_its_chunk_column() {
    assert_eq!(anchor_key([-1, 64, 16]), PlaceKey::new(-1, 1));
    assert_eq!(anchor_key([15, 64, 0]), PlaceKey::new(0, 0));
}

#[test]
fn a_placement_is_judged_and_applied_in_the_callers_mode_not_the_tables_flag() {
    // The tick writes `places.creative` at its start; a path that judges between a mode switch and
    // the next tick must still see its own mode (T §2.3: in Creative nothing expires).
    let key = PlaceKey::new(0, 0);
    let make = || {
        let mut t = founded(0, 0);
        assert!(t.remove_place(key, 2));
        t
    };
    // Creative asked, flag still false: three lived days on, the removed Place is still kept and restores.
    let t = make();
    assert!(!t.creative);
    assert_eq!(judge_placement(&t, 2, cell_in(0, 0), Some(&ME), 50, true), Ok(Some(Placement::Restore(key))));
    let mut t = make();
    assert!(apply_placement(&mut t, Placement::Restore(key), cell_in(0, 0), Some(&ME), 50, true));
    assert_eq!((t.places[&key].kind, t.places[&key].incarnation), (PlaceKind::Hearth, 1), "the same incarnation, nothing expired");
    // Survival asked, flag set the other way: it has expired, a new Place may be founded over it, and applying forgets it.
    let mut t = make();
    t.creative = true;
    assert!(matches!(judge_placement(&t, 2, cell_in(0, 0), Some(&ME), 50, false), Ok(Some(Placement::Found(_)))));
    assert!(!apply_placement(&mut t, Placement::Restore(key), cell_in(0, 0), Some(&ME), 50, false));
    assert!(!t.places.contains_key(&key), "forgotten");
}
