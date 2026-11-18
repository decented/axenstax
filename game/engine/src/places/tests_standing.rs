//! Pure tests of the deeds Built and Tended (T §7.2): the seen set, kept marks, the day mark's
//! count, admission, the 30-day drop and the 3-day rule. Each rule has a test that fails without it.

use super::standing::*;
use super::state::*;
use super::step::step_places;
use super::tests::{ctx, key, table, Fake};
use crate::authorship::AuthorKey;

fn guest() -> AuthorKey {
    AuthorKey::Npub("npub1guest".into())
}

fn other() -> AuthorKey {
    AuthorKey::Npub("npub1other".into())
}

fn cell(i: i32) -> Cell {
    (i, 70, 2)
}

fn place() -> Place {
    table(&[(0, 0)]).places.remove(&key(0, 0)).unwrap()
}

fn yes(_: Cell) -> Option<bool> {
    Some(true)
}

fn built_by(who: &AuthorKey) -> CellFacts {
    CellFacts { author: Some(who.clone()), kind: Some(DeedKind::Built) }
}

fn tended_by(who: &AuthorKey) -> CellFacts {
    CellFacts { author: Some(who.clone()), kind: Some(DeedKind::Tended) }
}

/// The guest places `n` blocks (cells 0..n) and every one of them stands, as Built.
fn builds(p: &mut Place, who: &AuthorKey, n: i32, lived: u32) -> std::collections::BTreeMap<Cell, CellFacts> {
    let mut facts = std::collections::BTreeMap::new();
    for i in 0..n {
        note_placed(p, who, "Wren", DeedKind::Built, cell(i), lived, &yes);
        facts.insert(cell(i), built_by(who));
    }
    facts
}

/// The guest plants `n` crops (cells 100..) and every one of them stands, as Tended.
fn plants(p: &mut Place, who: &AuthorKey, n: i32, lived: u32) -> std::collections::BTreeMap<Cell, CellFacts> {
    let mut facts = std::collections::BTreeMap::new();
    for i in 0..n {
        note_placed(p, who, "Wren", DeedKind::Tended, cell(100 + i), lived, &yes);
        facts.insert(cell(100 + i), tended_by(who));
    }
    facts
}

fn mark(p: &mut Place, lived: u32, facts: &std::collections::BTreeMap<Cell, CellFacts>) {
    day_mark_deeds(p, 1, lived, DEFAULT_STANDING_DEEDS, &|c| facts.get(&c).cloned());
}

#[test]
fn the_first_placement_makes_the_row_and_a_founder_or_member_makes_none() {
    let mut p = place();
    note_placed(&mut p, &guest(), "  Wren\u{7}  ", DeedKind::Built, cell(0), 7, &yes);
    let row = &p.pending[&guest()];
    assert_eq!((row.earned, row.welcomed, row.last_deed_lived_day), (0, false, 7), "no deed earned, today");
    let wren = clean_name("  Wren\u{7}  ");
    assert_eq!(row.last_name, wren, "the sanitised name");
    assert!(!row.last_name.contains('\u{7}'));
    assert!(row.seen.contains(DeedKind::Built, cell(0)));
    // A later placement adds its cell and never rewrites the name or the day.
    note_placed(&mut p, &guest(), "Somebody", DeedKind::Built, cell(1), 9, &yes);
    let row = &p.pending[&guest()];
    assert_eq!((row.last_name.as_str(), row.last_deed_lived_day, row.seen.len(DeedKind::Built)), (wren.as_str(), 7, 2));
    // The founder and a member have no row, and a Removed Place takes none.
    note_placed(&mut p, &AuthorKey::Local(0), "Founder", DeedKind::Built, cell(2), 7, &yes);
    p.members.insert(other(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
    note_placed(&mut p, &other(), "Member", DeedKind::Built, cell(3), 7, &yes);
    assert_eq!(p.pending.len(), 1, "only the guest has a row");
    p.kind = PlaceKind::Removed;
    note_placed(&mut p, &AuthorKey::Npub("npub1late".into()), "Late", DeedKind::Built, cell(4), 7, &yes);
    assert_eq!(p.pending.len(), 1, "a removed place makes no row");
}

#[test]
fn a_full_seen_set_drops_what_no_longer_qualifies_and_otherwise_takes_nothing_more() {
    let mut s = Seen::default();
    for i in 0..BUILT_SEEN_CAP as i32 {
        assert!(s.insert(DeedKind::Built, cell(i), &yes));
    }
    assert!(!s.insert(DeedKind::Built, cell(1000), &yes), "every cell still qualifies: the new one is left out");
    assert_eq!(s.len(DeedKind::Built), BUILT_SEEN_CAP);
    // Four cells no longer qualify (one of them kept, which always qualifies), one is unreadable.
    s.mark_kept(cell(0));
    let q = |c: Cell| match c.0 {
        0..=3 => Some(false),
        4 => None,
        _ => Some(true),
    };
    assert!(s.insert(DeedKind::Built, cell(1000), &q));
    assert!(s.contains(DeedKind::Built, cell(0)), "a kept cell stays");
    assert!(!s.contains(DeedKind::Built, cell(1)), "a failed cell is dropped");
    assert!(s.contains(DeedKind::Built, cell(4)), "an unreadable cell stays");
    assert_eq!(s.len(DeedKind::Built), BUILT_SEEN_CAP - 3 + 1);
    // Tended holds 16.
    let mut t = Seen::default();
    for i in 0..TENDED_SEEN_CAP as i32 {
        assert!(t.insert(DeedKind::Tended, cell(i), &yes));
    }
    assert!(!t.insert(DeedKind::Tended, cell(99), &yes));
}

#[test]
fn sixteen_blocks_make_built_and_fifteen_do_not() {
    let mut p = place();
    let facts = builds(&mut p, &guest(), 15, 3);
    mark(&mut p, 3, &facts);
    assert_eq!(p.pending[&guest()].earned, 0, "15 is short");
    assert_eq!(p.pending[&guest()].seen.len(DeedKind::Built), 15, "and they are still waiting");
    let mut facts = facts;
    note_placed(&mut p, &guest(), "Wren", DeedKind::Built, cell(15), 3, &yes);
    facts.insert(cell(15), built_by(&guest()));
    mark(&mut p, 4, &facts);
    assert_eq!(p.pending[&guest()].earned, DEED_BUILT, "16 is Built");
    assert_eq!(p.pending[&guest()].last_deed_lived_day, 4, "the day it was earned");
}

#[test]
fn eight_crops_make_tended_and_replanting_earns_no_more_than_planting_once() {
    let mut p = place();
    // Seven crops, pulled up and planted again over the same cells, are still seven.
    let facts = plants(&mut p, &guest(), 7, 1);
    for i in 0..7 {
        cell_cleared(&mut p, cell(100 + i), &guest(), Some(&tended_by(&guest())));
        note_placed(&mut p, &guest(), "Wren", DeedKind::Tended, cell(100 + i), 1, &yes);
    }
    assert_eq!(p.pending[&guest()].seen.len(DeedKind::Tended), 7);
    mark(&mut p, 1, &facts);
    assert_eq!(p.pending[&guest()].earned, 0, "replanting seven cells is not eight");
    note_placed(&mut p, &guest(), "Wren", DeedKind::Tended, cell(107), 1, &yes);
    let mut facts = facts;
    facts.insert(cell(107), tended_by(&guest()));
    mark(&mut p, 2, &facts);
    assert_eq!(p.pending[&guest()].earned, DEED_TENDED);
}

#[test]
fn a_cell_that_fails_the_day_marks_test_is_dropped_and_does_not_count() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 16, 1);
    // One block is now another player's, one is now a crop, one was cleared.
    facts.insert(cell(0), built_by(&other()));
    facts.insert(cell(1), tended_by(&guest()));
    facts.insert(cell(2), CellFacts { author: None, kind: None });
    mark(&mut p, 2, &facts);
    let row = &p.pending[&guest()];
    assert_eq!(row.earned, 0, "13 stand");
    assert_eq!(row.seen.len(DeedKind::Built), 13, "the three that fail are dropped");
}

#[test]
fn a_cell_in_an_unheld_column_neither_counts_nor_drops() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 16, 1);
    facts.remove(&cell(5));
    mark(&mut p, 2, &facts);
    assert_eq!(p.pending[&guest()].earned, 0, "15 can be read");
    assert!(p.pending[&guest()].seen.contains(DeedKind::Built, cell(5)), "the unread one waits");
    facts.insert(cell(5), built_by(&guest()));
    mark(&mut p, 3, &facts);
    assert_eq!(p.pending[&guest()].earned, DEED_BUILT, "read at the next mark, it counts");
}

#[test]
fn a_cell_another_player_cleared_counts_once_as_kept_and_is_then_dropped() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 16, 1);
    // A member clears three of the guest's blocks before the day mark.
    for i in 0..3 {
        let f = facts[&cell(i)].clone();
        assert!(cell_cleared(&mut p, cell(i), &other(), Some(&f)), "marked kept");
        facts.insert(cell(i), CellFacts { author: None, kind: None });
    }
    mark(&mut p, 2, &facts);
    let row = &p.pending[&guest()];
    assert_eq!(row.earned, DEED_BUILT, "13 stand and 3 are kept: 16");
    // Short by one: the kept cells count at this mark and are gone for the next.
    let mut q = place();
    let mut facts = builds(&mut q, &guest(), 14, 1);
    let f = facts[&cell(0)].clone();
    cell_cleared(&mut q, cell(0), &other(), Some(&f));
    facts.insert(cell(0), CellFacts { author: None, kind: None });
    mark(&mut q, 2, &facts);
    assert_eq!(q.pending[&guest()].earned, 0, "13 and 1 kept is 14, short");
    assert!(!q.pending[&guest()].seen.contains(DeedKind::Built, cell(0)), "the kept cell is dropped once it has counted");
    note_placed(&mut q, &guest(), "Wren", DeedKind::Built, cell(14), 2, &yes);
    note_placed(&mut q, &guest(), "Wren", DeedKind::Built, cell(15), 2, &yes);
    facts.insert(cell(14), built_by(&guest()));
    facts.insert(cell(15), built_by(&guest()));
    mark(&mut q, 3, &facts);
    assert_eq!(q.pending[&guest()].earned, 0, "15 stand and the kept one is not counted twice");
}

#[test]
fn the_guests_own_edit_and_every_other_end_of_eligibility_give_no_kept_credit() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 16, 1);
    // The guest's own clearing takes the cell out of its set.
    let f = facts[&cell(0)].clone();
    assert!(!cell_cleared(&mut p, cell(0), &guest(), Some(&f)));
    assert!(!p.pending[&guest()].seen.contains(DeedKind::Built, cell(0)));
    // A cell that no longer qualifies is not marked kept by a member's edit.
    facts.insert(cell(1), built_by(&other()));
    let f = facts[&cell(1)].clone();
    assert!(!cell_cleared(&mut p, cell(1), &other(), Some(&f)), "not the guest's block any more");
    assert!(!p.pending[&guest()].seen.is_kept(DeedKind::Built, cell(1)));
    // Movement, a stamp and an operator command forget the cell outright.
    forget_cell(&mut p, cell(2));
    assert!(!p.pending[&guest()].seen.contains(DeedKind::Built, cell(2)));
    forget_cell(&mut p, cell(3));
    facts.insert(cell(2), CellFacts { author: None, kind: None });
    facts.insert(cell(3), CellFacts { author: None, kind: None });
    mark(&mut p, 2, &facts);
    assert_eq!(p.pending[&guest()].earned, 0, "12 stand, nothing was kept");
}

/// A kept mark is credit already given (T §7.2, J13): a movement, a stamp or a command that
/// forgets the cell afterwards drops only an unkept entry. A guest placing into its own kept cell
/// still clears the mark (the new block counts instead).
#[test]
fn forgetting_a_cell_drops_an_unkept_entry_and_leaves_a_kept_mark() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 17, 1);
    // A member clears cell 0 (kept); cell 1 is unkept and then forgotten; cell 0 is forgotten too.
    let f = facts[&cell(0)].clone();
    assert!(cell_cleared(&mut p, cell(0), &other(), Some(&f)));
    facts.insert(cell(0), CellFacts { author: None, kind: None });
    forget_cell(&mut p, cell(0));
    forget_cell(&mut p, cell(1));
    let seen = &p.pending[&guest()].seen;
    assert!(seen.is_kept(DeedKind::Built, cell(0)), "a forgotten cell keeps its kept mark");
    assert!(!seen.contains(DeedKind::Built, cell(1)), "an unkept entry goes");
    facts.insert(cell(1), CellFacts { author: None, kind: None });
    mark(&mut p, 2, &facts);
    assert_eq!(p.pending[&guest()].earned, DEED_BUILT, "15 stand and the kept one counts: 16 (a forgotten unkept cell would be 15)");
}

#[test]
fn two_kinds_of_deed_admit_a_guest_under_the_name_last_seen_and_one_do_not() {
    let mut p = place();
    let mut facts = builds(&mut p, &guest(), 16, 3);
    mark(&mut p, 3, &facts);
    assert!(p.pending.contains_key(&guest()), "one kind is not enough");
    assert!(!p.members.contains_key(&guest()));
    facts.extend(plants(&mut p, &guest(), 8, 3));
    assert!(refresh_name(&mut p, &guest(), "Wren the Second"));
    let seq = p.next_seq;
    mark(&mut p, 4, &facts);
    assert!(!p.pending.contains_key(&guest()), "the pending row is gone");
    let m = &p.members[&guest()];
    assert_eq!((m.joined_lived_day, m.joined_seq, m.last_name.as_str()), (4, seq, "Wren the Second"));
    assert_eq!(p.next_seq, seq + 1, "reserved, read by nothing");
    assert_eq!(p.founder, Some(AuthorKey::Local(0)), "nobody becomes the founder");
}

#[test]
fn a_welcome_needs_one_deed_fewer_but_never_none_and_the_operators_number_counts() {
    assert_eq!(deeds_needed(2, false), 2);
    assert_eq!(deeds_needed(2, true), 1);
    assert_eq!(deeds_needed(1, true), 1, "never fewer than one");
    assert_eq!(deeds_needed(4, false), 4);
    let mut p = place();
    let facts = builds(&mut p, &guest(), 16, 3);
    p.pending.get_mut(&guest()).unwrap().welcomed = true;
    mark(&mut p, 3, &facts);
    assert!(p.members.contains_key(&guest()), "welcomed: Built alone is enough");
    let mut q = place();
    let facts = builds(&mut q, &guest(), 16, 3);
    day_mark_deeds(&mut q, 1, 3, 3, &|c| facts.get(&c).cloned());
    assert!(!q.members.contains_key(&guest()), "an operator's 3 wants three kinds");
    day_mark_deeds(&mut q, 1, 3, 1, &|c| facts.get(&c).cloned());
    assert!(q.members.contains_key(&guest()), "an operator's 1 wants one (already earned: kept)");
}

#[test]
fn a_pending_row_is_dropped_after_thirty_lived_days_with_no_new_deed() {
    let mut p = place();
    note_placed(&mut p, &guest(), "Wren", DeedKind::Built, cell(0), 10, &yes);
    let facts = std::collections::BTreeMap::new();
    mark(&mut p, 39, &facts);
    assert!(p.pending.contains_key(&guest()), "29 days on, the row stays");
    mark(&mut p, 40, &facts);
    assert!(!p.pending.contains_key(&guest()), "30 days on, it is dropped");
    // A new deed resets the count.
    let mut q = place();
    let facts = builds(&mut q, &guest(), 16, 10);
    mark(&mut q, 35, &facts);
    assert_eq!(q.pending[&guest()].last_deed_lived_day, 35);
    mark(&mut q, 64, &facts);
    assert!(q.pending.contains_key(&guest()), "counted from the deed, not from the row");
    mark(&mut q, 65, &facts);
    assert!(!q.pending.contains_key(&guest()));
}

#[test]
fn a_new_member_cannot_break_the_hearth_for_three_lived_days() {
    let mut p = place();
    p.life_known = true;
    let facts = builds(&mut p, &guest(), 16, 3);
    let mut facts = facts;
    facts.extend(plants(&mut p, &guest(), 8, 3));
    mark(&mut p, 5, &facts);
    assert!(p.members.contains_key(&guest()));
    let g = Some(guest());
    assert_eq!(break_rule(&p, g.as_ref(), 5), Err(BreakRefusal::NotYet), "the day they join");
    assert_eq!(break_rule(&p, g.as_ref(), 7), Err(BreakRefusal::NotYet), "two lived days on");
    assert_eq!(break_rule(&p, g.as_ref(), 8), Ok(()), "three lived days on");
}

#[test]
fn a_name_is_refreshed_only_when_it_changes_and_never_blanked() {
    let mut p = place();
    p.members.insert(other(), Member { joined_seq: 1, joined_lived_day: 1, last_name: "Old".into() });
    note_placed(&mut p, &guest(), "First", DeedKind::Built, cell(0), 1, &yes);
    assert!(!refresh_name(&mut p, &guest(), "First"), "unchanged");
    assert!(refresh_name(&mut p, &guest(), "Second"));
    assert!(!refresh_name(&mut p, &guest(), "\u{7}"), "nothing left of it: never blanks");
    assert_eq!(p.pending[&guest()].last_name, "Second");
    assert!(refresh_name(&mut p, &other(), "New"));
    assert_eq!(p.members[&other()].last_name, "New");
    assert!(!refresh_name(&mut p, &AuthorKey::Npub("npub1nobody".into()), "Nobody"));
}

#[test]
fn seen_sets_are_runtime_only_and_empty_after_a_save_and_load() {
    let mut t = table(&[(0, 0)]);
    let facts = {
        let p = t.places.get_mut(&key(0, 0)).unwrap();
        let facts = builds(p, &guest(), 10, 1);
        cell_cleared(p, cell(0), &other(), Some(&facts[&cell(0)]));
        p.pending.get_mut(&guest()).unwrap().earned = DEED_TENDED;
        facts
    };
    assert_eq!(facts.len(), 10);
    let (restored, _) = Places::from_saved(t.to_saved(2));
    let row = &restored.places[&key(0, 0)].pending[&guest()];
    assert!(row.seen.is_empty(), "no seen cell and no kept mark survive");
    assert_eq!(row.earned, DEED_TENDED, "an earned deed does");
    assert_eq!(row.last_name, "Wren", "and the name");
    assert_eq!(restored, t, "a seen set is no part of a table's identity");
}

#[test]
fn the_step_runs_the_deed_checks_at_the_day_mark_and_only_there() {
    let mut t = table(&[(0, 0)]);
    let mut w = Fake::new();
    {
        let p = t.places.get_mut(&key(0, 0)).unwrap();
        w.facts = builds(p, &guest(), 16, 0);
        w.facts.extend(plants(p, &guest(), 8, 0));
    }
    // Inside day 0 nothing is judged, however many steps run.
    for tick in [20u64, 40, 23_980] {
        step_places(&mut t, &ctx(2, tick, true), &mut w);
    }
    assert!(t.places[&key(0, 0)].pending.contains_key(&guest()), "no day mark yet");
    // The first step of day 1 judges, and admits.
    let mut c = ctx(2, 24_000, true);
    c.lived_day = 1;
    step_places(&mut t, &c, &mut w);
    assert!(t.places[&key(0, 0)].members.contains_key(&guest()), "admitted at the day mark");
    assert_eq!(t.places[&key(0, 0)].members[&guest()].joined_lived_day, 1);
}
