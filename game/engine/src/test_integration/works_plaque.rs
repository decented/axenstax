//! Tier 3 S9-8 — the Work Plaque, thanks, Ribbons and garlands at local seats (plan §S9-8; Spec W §4.2, §4.3).
//!
//! A raised Lighthouse at `STONE` in the Town at `PLACE`: deeds for A ("Chose it", "Laid the footing", "At the
//! raising"), B ("Laid the tower", "At the raising"), C ("Set a keystone") and the unbound home credit ("At the
//! raising"); its plaque one above and four south of the stone. Roster names: Ada, Bea, Cal.

use super::works_build::{fill_chunks, person, picked, A, B, BASE, C, PLACE, STONE};
use crate::authorship::AuthorKey;
use crate::block;
use crate::persona_bound;
use crate::places::state::Cell;
use crate::works::holder::Holder;
use crate::works::names::{self, Route};
use crate::works::plaque::{self, GarlandRefusal, RibbonArm, RibbonRefusal, ThanksRefusal, AND_OTHERS, A_RIBBON, NAMES_A_LINE};
use crate::works::state::{SavedWork, Setter, Thanks, WorkKey};
use crate::world::World;

const PLAQUE: Cell = (8, BASE + 1, 12);
/// A free cell on the site's ground, for a Ribbon.
const SPOT: Cell = (14, BASE, 14);
const D: [u8; 32] = [0xD4; 32];

fn at(w: &World) -> usize {
    w.works.at_stone(STONE).expect("the Work")
}

fn row(w: &World) -> SavedWork {
    w.works.get(at(w)).unwrap().clone()
}

fn name(w: &mut World, k: [u8; 32], n: &str) {
    let mut names: Vec<(AuthorKey, String)> =
        [(A, "Ada"), (B, "Bea"), (C, "Cal")].iter().map(|(k, n)| (AuthorKey::Npub(super::works_build::npub(*k)), n.to_string())).collect();
    names.retain(|(a, _)| *a != AuthorKey::Npub(super::works_build::npub(k)));
    if !n.is_empty() {
        names.push((AuthorKey::Npub(super::works_build::npub(k)), n.to_string()));
    }
    w.places.roster.set(names);
}

/// The raised Lighthouse (see the module doc).
fn raised() -> World {
    let (mut w, _) = picked();
    let a = at(&w);
    assert!(w.works.grow(a, |r| {
        r.stage = 3;
        r.step = 0;
        r.finished_day = Some(9);
        r.size = 1;
        r.raisings = vec![(9, 1)];
        r.sockets = vec![(0, Setter::Person(person(C))), (1, Setter::Hand), (2, Setter::Hand), (3, Setter::Hand)];
        r.socket_seats.clear();
        r.laid.clear();
        r.planted.clear();
        r.grown.clear();
        r.stage_anchor = None;
        r.stage_starter = None;
        r.deeds = vec![
            (0, 0, person(A)),
            (1, 0, person(A)),
            (1, 1, person(B)),
            (2, 3, person(C)),
            (5, 3, person(A)),
            (5, 3, person(B)),
            (5, 3, WorkKey::Home),
        ];
    }));
    w.set_block(PLAQUE.0, PLAQUE.1, PLAQUE.2, block::WORK_PLAQUE);
    w.places.roster.set([(A, "Ada"), (B, "Bea"), (C, "Cal")].iter().map(|(k, n)| (AuthorKey::Npub(super::works_build::npub(*k)), n.to_string())));
    w
}

fn holder(w: &World, seat: usize, opening: u64) -> Holder {
    Holder::open(w, seat, STONE, opening, 0)
}

/// Persona `k` at seat 0 gives its thanks to `to` for `part`, on day 12.
fn thank_as(w: &mut World, k: [u8; 32], to: &WorkKey, part: u8) -> Result<(), ThanksRefusal> {
    let _g = persona_bound::bound_as(1, Some(k));
    let h = holder(w, 0, 1);
    plaque::thank(w, 0, &h, to, part, 12, || None)
}

/// Persona `k` at seat 0, armed with the Ribbon of `from`'s thanks, hangs it at `cell`.
fn hang_as(w: &mut World, k: [u8; 32], from: [u8; 32], cell: Cell) -> Result<(), RibbonRefusal> {
    let _g = persona_bound::bound_as(1, Some(k));
    let arm = RibbonArm { holder: holder(w, 0, 1), from: person(from) };
    plaque::place_ribbon(w, 0, &arm, cell, gate(cell))
}

/// The ordinary Survival edit gate, aimed at the block under `cell`.
fn gate(cell: Cell) -> plaque::RibbonEdit {
    plaque::RibbonEdit { creative: false, edit: true, on: (cell.0, cell.1 - 1, cell.2) }
}

fn body(w: &World, viewer: Option<&WorkKey>) -> plaque::WorkBody {
    plaque::view_body(w, at(w), viewer, Route::Local).expect("the plaque's body")
}

// ── Thanks ───────────────────────────────────────────────────────────

#[test]
fn a_thanks_cannot_name_its_giver() {
    let mut w = raised();
    name(&mut w, B, "Zebedee");
    assert_eq!(thank_as(&mut w, B, &person(A), 0), Ok(()));
    let r = row(&w);
    assert_eq!(r.thanks, vec![Thanks { from: person(B), to: person(A), part: 0, day: 12 }], "keys, a part and a day");
    let rows = crate::works::save::encode(&w.works.to_saved()).unwrap().rows;
    assert!(!rows.windows(7).any(|s| s == b"Zebedee"), "no name in field 69");
    // The giver's line reads the roster at display, so a later name is the one shown.
    name(&mut w, B, "Bertha");
    let a_view = body(&w, Some(&person(A)));
    assert!(a_view.thanks[0].text.contains("Bertha") && !a_view.thanks[0].text.contains("Zebedee"), "{:?}", a_view.thanks);
}

#[test]
fn one_thanks_per_participant_per_work() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, A, &person(B), 1), Ok(()));
    assert_eq!(thank_as(&mut w, A, &person(C), 3), Err(ThanksRefusal::Given), "a thanks is final");
    assert_eq!(thank_as(&mut w, A, &person(B), 0), Err(ThanksRefusal::Given));
    assert_eq!(row(&w).thanks.len(), 1);
    assert!(body(&w, Some(&person(A))).offer.is_none(), "no offer once given");
    // Never to oneself, and never by someone off the deed list.
    assert_eq!(thank_as(&mut w, B, &person(B), 0), Err(ThanksRefusal::NotThankable));
    assert_eq!(thank_as(&mut w, D, &person(A), 0), Err(ThanksRefusal::NotYours));
    assert_eq!(row(&w).thanks.len(), 1);
}

#[test]
fn a_home_player_can_be_thanked_and_someone_cannot() {
    let mut w = raised();
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.deeds.push((5, 3, WorkKey::Someone))));
    let offer = body(&w, Some(&person(A))).offer.expect("A may thank");
    let to: Vec<&WorkKey> = offer.to.iter().map(|(k, _)| k).collect();
    assert_eq!(to, vec![&person(B), &person(C), &WorkKey::Home], "people on the deed list, not the viewer, the named first");
    // The unbound home credit (seat 0 signed out) may give one, to a person.
    {
        let _g = persona_bound::bound_as(9, None);
        let h = holder(&w, 0, 2);
        assert_eq!(plaque::thank(&mut w, 0, &h, &person(C), 3, 12, || None), Ok(()));
    }
    assert_eq!(row(&w).thanks[0].from, WorkKey::Home);
    // On a world owned by D, B acting binds nothing: the home credit stays a person of its own, and can be thanked.
    {
        let _g = persona_bound::bound_as(1, Some(B));
        for (to, left) in [(WorkKey::Someone, Err(ThanksRefusal::NotThankable)), (WorkKey::Home, Ok(()))] {
            let h = holder(&w, 0, 3);
            let owner = || Some(super::works_build::npub(D));
            assert_eq!(plaque::thank(&mut w, 0, &h, &to, 0, 12, owner), left);
        }
    }
    assert_eq!(row(&w).home_as, None);
    assert_eq!(row(&w).thanks.len(), 2);
    // A proven persona acting at seat 0 on an unowned world binds the home credit to itself (plan §3): its thanks
    // was the home credit's, so it has given.
    assert_eq!(thank_as(&mut w, A, &person(B), 0), Err(ThanksRefusal::Given));
    assert_eq!(row(&w).thanks[0].from, person(A));
}

#[test]
fn a_thanks_against_a_changed_rev_is_refused() {
    let mut w = raised();
    let _g = persona_bound::bound_as(1, Some(A));
    let h = holder(&w, 0, 1);
    // Another persona's thanks lands between the opening and this commit: the row's rev moves on.
    assert_eq!(thank_as(&mut w, C, &person(B), 3), Ok(()));
    assert_eq!(plaque::thank(&mut w, 0, &h, &person(B), 1, 12, || None), Err(ThanksRefusal::LookAgain));
    assert_eq!(row(&w).thanks.len(), 1);
    let fresh = holder(&w, 0, 3);
    assert_eq!(plaque::thank(&mut w, 0, &fresh, &person(B), 1, 12, || None), Ok(()), "open it again and it lands");
}

#[test]
fn a_thanks_left_today_is_found_by_its_receiver_next_week() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 3), Ok(()));
    // A week on, a restore between: the thanks waits at the plaque.
    crate::works::save::reconcile(&mut w);
    let page = body(&w, Some(&person(A))).thanks;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].from, person(B));
    assert!(page[0].text.contains("Bea") && page[0].text.contains("lamp room") && page[0].text.contains("12"), "{}", page[0].text);
    assert!(!page[0].hung);
    let _g = persona_bound::bound_as(1, Some(A));
    let near = glam::Vec3::new(PLAQUE.0 as f32 + 0.5, PLAQUE.1 as f32, PLAQUE.2 as f32 + 8.0);
    assert_eq!(plaque::lights(&w, 0, near), vec![PLAQUE], "8 blocks: the light");
    assert!(plaque::lights(&w, 0, near + glam::Vec3::new(0.0, 0.0, 0.6)).is_empty(), "past 8 blocks: none");
}

#[test]
fn two_keys_with_one_label_stay_two_lines_and_route_thanks_by_key() {
    let mut w = raised();
    name(&mut w, C, "Bea");
    let lines = body(&w, Some(&person(A))).lines;
    assert!(lines.iter().any(|l| l.starts_with("Laid the tower") && l.contains("Bea")));
    assert!(lines.iter().any(|l| l.starts_with("Set a keystone") && l.contains("Bea")), "{lines:?}");
    let offer = body(&w, Some(&person(A))).offer.unwrap();
    assert_eq!(offer.to.len(), 3, "two keys, two entries, and the home player");
    assert!(offer.to[..2].iter().all(|(_, l)| l.starts_with("Bea (")), "told apart (S9-9 carry-in)");
    assert_eq!(thank_as(&mut w, A, &person(C), 3), Ok(()));
    assert_eq!(row(&w).thanks[0].to, person(C), "routed by key, not the label");
    assert!(body(&w, Some(&person(B))).thanks.is_empty(), "the other Bea has none");
    assert_eq!(body(&w, Some(&person(C))).thanks.len(), 1);
}

// ── Names ────────────────────────────────────────────────────────────

/// Field 69 holds no name: every field of a row, a thanks and a Ribbon row is named here with its type, and the only
/// text in any of them is a `WorkKey` (an npub, or none). A new field fails to compile until it is listed.
#[test]
fn field_69_holds_no_name() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 0), Ok(()));
    assert_eq!(hang_as(&mut w, A, B, SPOT), Ok(()));
    let SavedWork {
        id: _,
        place: _,
        incarnation: _,
        stone: _,
        stage: _,
        step: _,
        step_started_tick: _,
        started_day: _,
        finished_day: _,
        size: _,
        home_as,
        stage_anchor: _,
        stage_starter,
        stage_starter_proven: _,
        last_hand_day: _,
        hands_ready: _,
        hands_used_keystones: _,
        hands_used_raise: _,
        sockets,
        socket_seats: _,
        laid,
        planted,
        grown,
        deeds,
        thanks,
        ribbons,
        raisings: _,
    } = row(&w);
    let _: (Option<WorkKey>, Option<WorkKey>, Vec<(u8, Setter)>) = (home_as, stage_starter, sockets);
    let _: (Vec<(WorkKey, Vec<Cell>)>, Vec<(Cell, WorkKey)>, Vec<(u16, u8, i16, Option<WorkKey>)>) = (laid, planted, grown);
    let _: Vec<(u8, u8, WorkKey)> = deeds;
    let Thanks { from, to, part: _, day: _ } = thanks[0].clone();
    let _: (WorkKey, WorkKey) = (from, to);
    let _: Vec<(Cell, WorkKey)> = ribbons.clone();
    assert_eq!(ribbons, vec![(SPOT, person(B))]);
    let rows = crate::works::save::encode(&w.works.to_saved()).unwrap().rows;
    for n in [&b"Ada"[..], b"Bea", b"Cal"] {
        assert!(!rows.windows(n.len()).any(|s| s == n), "no roster name in field 69");
    }
}

#[test]
fn a_ribbon_shows_the_givers_current_label_resolved_at_display() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    assert_eq!(hang_as(&mut w, A, B, SPOT), Ok(()));
    assert_eq!(plaque::ribbon_text(&w, SPOT, Route::Local), "Thanks from Bea, for the tower of The Lighthouse.");
    name(&mut w, B, "Bertha");
    assert_eq!(plaque::ribbon_text(&w, SPOT, Route::Local), "Thanks from Bertha, for the tower of The Lighthouse.", "the Ribbon follows");
    name(&mut w, B, "");
    assert_eq!(plaque::ribbon_text(&w, SPOT, Route::Joined), "Thanks from a traveller, for the tower of The Lighthouse.");
    // A Ribbon with no record (a fork, an import) says only what it is.
    let other = (SPOT.0 - 1, SPOT.1, SPOT.2);
    w.set_block(other.0, other.1, other.2, block::RIBBON);
    assert_eq!(plaque::ribbon_text(&w, other, Route::Local), A_RIBBON);
}

#[test]
fn a_host_local_label_is_never_used_for_home_on_either_route() {
    let mut w = raised();
    w.places.roster.set([(AuthorKey::Local(0), "Player 1".to_string()), (AuthorKey::Local(1), "Player 2".to_string())]);
    for route in [Route::Local, Route::Joined] {
        assert_eq!(names::label(&w, PLACE, &WorkKey::Home, route), names::A_HOME_PLAYER);
        assert_eq!(names::label(&w, PLACE, &WorkKey::Someone, route), names::SOMEONE_WHO_WAS_HERE);
        let b = plaque::view_body(&w, at(&w), Some(&WorkKey::Home), route).unwrap();
        assert!(b.lines.iter().all(|l| !l.contains("Player")), "{:?}", b.lines);
        assert!(b.lines.iter().any(|l| l.starts_with("At the raising") && l.contains(names::A_HOME_PLAYER)), "{:?}", b.lines);
    }
    // A member row's kept name is used when the persona is not present.
    w.places.places.get_mut(&PLACE).unwrap().members.insert(
        AuthorKey::Npub(super::works_build::npub(C)),
        crate::places::state::Member { joined_seq: 3, joined_lived_day: 0, last_name: "Calla".into() },
    );
    assert_eq!(names::label(&w, PLACE, &person(C), Route::Local), "Calla");
}

// ── Persona ──────────────────────────────────────────────────────────

#[test]
fn thanks_waiting_for_a_are_not_shown_to_b_at_seat_0() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, C, &person(A), 3), Ok(()));
    let near = glam::Vec3::new(PLAQUE.0 as f32, PLAQUE.1 as f32, PLAQUE.2 as f32 + 2.0);
    {
        let _g = persona_bound::bound_as(1, Some(B));
        assert!(plaque::lights(&w, 0, near).is_empty(), "B at seat 0 sees no light");
        assert!(body(&w, Some(&person(B))).thanks.is_empty());
    }
    let _g = persona_bound::bound_as(2, Some(A));
    assert_eq!(plaque::lights(&w, 0, near), vec![PLAQUE]);
    assert!(plaque::lights(&w, 1, near).is_empty(), "seat 1 is another person, not A");
}

#[test]
fn an_armed_ribbon_drops_on_a_quick_sign_out_and_back_as_a() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let _g = persona_bound::bound_as(1, Some(A));
    let arm = RibbonArm { holder: holder(&w, 0, 7), from: person(B) };
    assert!(arm.holds(&w, 0, 0, false));
    persona_bound::rebind(2, None);
    persona_bound::rebind(3, Some(A));
    assert!(!arm.holds(&w, 0, 0, false), "a new sign-in, even as A, drops it");
    assert_eq!(plaque::place_ribbon(&mut w, 0, &arm, SPOT, gate(SPOT)), Err(RibbonRefusal::SignedIn));
    assert!(row(&w).ribbons.is_empty());
    assert_eq!(w.get_block(SPOT.0, SPOT.1, SPOT.2), block::AIR);
}

#[test]
fn a_plaque_window_drops_on_b_signing_in() {
    let mut w = raised();
    let _g = persona_bound::bound_as(1, Some(A));
    let h = holder(&w, 0, 1);
    assert!(h.holds(&w, 0, 0, false));
    persona_bound::rebind(2, Some(B));
    assert!(!h.holds(&w, 0, 0, false), "B signing in drops A's window");
    assert_eq!(plaque::thank(&mut w, 0, &h, &person(C), 3, 12, || None), Err(ThanksRefusal::SignedIn));
    assert!(row(&w).thanks.is_empty());
}

#[test]
fn a_thanks_commit_racing_a_sign_in_change_is_refused() {
    let mut w = raised();
    let _g = persona_bound::bound_as(1, Some(A));
    let h = holder(&w, 0, 1);
    persona_bound::before_commit(|| persona_bound::rebind(2, Some(B)));
    assert_eq!(plaque::thank(&mut w, 0, &h, &person(C), 3, 12, || None), Err(ThanksRefusal::SignedIn));
    assert!(row(&w).thanks.is_empty(), "nothing recorded under the new sign-in");
}

#[test]
fn an_armed_ribbon_drops_on_death_world_exit_and_same_frame_reopen() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let _g = persona_bound::bound_as(1, Some(A));
    let arm = RibbonArm { holder: holder(&w, 0, 4), from: person(B) };
    assert!(arm.holds(&w, 0, 0, false), "armed");
    assert!(!arm.holds(&w, 0, 0, true), "death");
    assert!(!arm.holds(&w, 0, 1, false), "a world change or exit (a new visit)");
    // The thanks it was armed with is no longer the seat's to hang (B's thanks gone with a wash).
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.thanks.clear()));
    assert!(!arm.holds(&w, 0, 0, false), "the thanks is gone");
}

// ── Ribbons ──────────────────────────────────────────────────────────

#[test]
fn a_ribbon_can_be_hung_once_per_thanks_and_rehung_after_a_break() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    assert_eq!(hang_as(&mut w, B, B, SPOT), Err(RibbonRefusal::NotYours), "only the receiver hangs it");
    assert_eq!(hang_as(&mut w, A, C, SPOT), Err(RibbonRefusal::NotYours), "no thanks from C");
    assert_eq!(hang_as(&mut w, A, B, PLAQUE), Err(RibbonRefusal::NotHere), "only into an empty cell");
    assert_eq!(hang_as(&mut w, A, B, (SPOT.0, crate::world::WORLD_HEIGHT, SPOT.2)), Err(RibbonRefusal::NotHere), "not above the world");
    assert_eq!(hang_as(&mut w, A, B, SPOT), Ok(()));
    assert_eq!(w.get_block(SPOT.0, SPOT.1, SPOT.2), block::RIBBON);
    assert!(body(&w, Some(&person(A))).thanks[0].hung);
    let elsewhere = (SPOT.0 + 1, SPOT.1, SPOT.2);
    assert_eq!(hang_as(&mut w, A, B, elsewhere), Err(RibbonRefusal::Hung), "one Ribbon per thanks");
    // Broken by any path: the funnel drops its row, and it can be hung again.
    w.set_block(SPOT.0, SPOT.1, SPOT.2, block::AIR);
    assert!(row(&w).ribbons.is_empty());
    assert_eq!(hang_as(&mut w, A, B, elsewhere), Ok(()));
    assert_eq!(row(&w).ribbons, vec![(elsewhere, person(B))]);
}

#[test]
fn a_ribbon_in_a_foreign_plot_or_commons_is_refused() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let far = (60, BASE, 60);
    fill_chunks(&mut w, (40, BASE - 1, 40), (90, BASE + 1, 90));
    w.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::LocalPlayer(1), far.0, far.1, far.2));
    assert_eq!(hang_as(&mut w, A, B, (far.0 + 1, far.1, far.2)), Err(RibbonRefusal::ForeignPlot));
    let commons = (80, BASE, 80);
    w.set_block(commons.0, commons.1, commons.2, block::COMMONS_STONE);
    assert_eq!(hang_as(&mut w, A, B, (commons.0 + 2, commons.1, commons.2)), Err(RibbonRefusal::Commons));
    assert!(row(&w).ribbons.is_empty());
    // At seat 0's own plot it hangs.
    w.plots.clear();
    w.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::LocalPlayer(0), far.0, far.1, far.2));
    assert_eq!(hang_as(&mut w, A, B, (far.0 + 1, far.1, far.2)), Ok(()));
}

#[test]
fn a_ribbon_past_the_cap_is_refused() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    // Fill the field: Works in other places until no pick fits, then Ribbon rows on them until none does.
    let mut n = 1;
    while w.works.pick(crate::works::testing::chosen(crate::places::state::PlaceKey::new(n, 0), (n * 16 + 8, BASE, 8))).is_ok() {
        n += 1;
    }
    // Thanks first (the reader refuses an orphan Ribbon, S9-9 carry-in), then a Ribbon for each, until the field
    // refuses one for room; a row the reader would refuse moves on to the next row.
    let mut givers: Vec<(usize, WorkKey)> = Vec::new();
    'thanks: for at_row in 1..w.works.len() {
        for i in 0..crate::works::state::MAX_THANKS {
            let mut g = D;
            g[0] = i as u8;
            g[1] = at_row as u8;
            match w.works.append(at_row, |r| r.thanks.push(Thanks { from: person(g), to: person(A), part: 0, day: 1 })) {
                Ok(()) => givers.push((at_row, person(g))),
                Err(crate::works::table::Refused::NoRoom) => break 'thanks,
                Err(crate::works::table::Refused::Invalid(_)) => break,
            }
        }
    }
    let mut full = false;
    for (n, (at_row, g)) in givers.into_iter().enumerate() {
        match w.works.append(at_row, |r| r.ribbons.push(((n as i32, BASE, 0), g))) {
            Ok(()) => {}
            Err(crate::works::table::Refused::NoRoom) => {
                full = true;
                break;
            }
            Err(crate::works::table::Refused::Invalid(_)) => {}
        }
    }
    assert!(full, "the field filled");
    let before = row(&w);
    assert_eq!(hang_as(&mut w, A, B, SPOT), Err(RibbonRefusal::NoRoom));
    assert_eq!(row(&w), before);
    assert_eq!(w.get_block(SPOT.0, SPOT.1, SPOT.2), block::AIR, "no block without its record");
}

#[test]
fn restore_drops_a_ribbon_row_whose_block_is_gone() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    assert_eq!(thank_as(&mut w, C, &person(A), 3), Ok(()));
    let other = (SPOT.0 + 2, SPOT.1, SPOT.2);
    let a = at(&w);
    // Two rows as a save holds them: one whose block stands, one whose block did not come back.
    assert!(w.works.append(a, |r| r.ribbons = vec![(SPOT, person(B)), (other, person(C))]).is_ok());
    w.set_block(SPOT.0, SPOT.1, SPOT.2, block::RIBBON);
    crate::works::save::reconcile(&mut w);
    assert_eq!(row(&w).ribbons, vec![(SPOT, person(B))], "the row without its block is dropped");
}

// ── Garlands ─────────────────────────────────────────────────────────

#[test]
fn a_garland_is_once_per_participant_per_session_and_draws_at_most_eight() {
    let mut w = raised();
    // D is no one on the deed list: a visitor.
    {
        let _g = persona_bound::bound_as(1, Some(D));
        let h = holder(&w, 0, 1);
        assert!(body(&w, Some(&person(D))).may_garland);
        assert_eq!(plaque::give_garland(&mut w, 0, &h), Ok(()));
        assert_eq!(plaque::give_garland(&mut w, 0, &h), Err(GarlandRefusal::Given), "once per session");
        assert!(!body(&w, Some(&person(D))).may_garland);
    }
    {
        let _g = persona_bound::bound_as(2, Some(A));
        let h = holder(&w, 0, 2);
        assert_eq!(plaque::give_garland(&mut w, 0, &h), Err(GarlandRefusal::OnTheList), "the deed list thanks instead");
        assert!(!body(&w, Some(&person(A))).may_garland);
    }
    assert_eq!(body(&w, None).garlands, 1);
    let work = crate::works::holder::WorkRef { place: PLACE, incarnation: row(&w).incarnation, id: row(&w).id };
    for k in 10..30u8 {
        w.works_garlands.give(work, person([k; 32]));
    }
    assert_eq!(body(&w, None).garlands, plaque::GARLANDS_DRAWN, "at most eight drawn");
    // World close clears them.
    w.clear();
    assert_eq!(w.works_garlands.drawn(work), 0);
}

#[test]
fn garlands_are_in_no_save_no_checkpoint_and_no_digest() {
    let mut w = raised();
    let before = crate::works::save::capture(&w);
    let work = crate::works::holder::WorkRef { place: PLACE, incarnation: row(&w).incarnation, id: row(&w).id };
    assert!(w.works_garlands.give(work, person(D)));
    assert_eq!(w.works_garlands.drawn(work), 1);
    assert_eq!(crate::works::save::capture(&w), before, "field 69 (the save, the checkpoint and the digest read it) is unchanged");
    // No saved, checkpointed or digested path names them. (S9-9, per the plan: a joiner is sent two per-viewer bits,
    // `works_wire::FLAG_GARLANDS` and `FLAG_YOU_GARLANDED`, and the plaque body's drawn marks, never a count of givers;
    // so `protocol.rs`'s v111 entry names them and is no longer in this list.)
    let src = super::pace_lint::src_dir();
    for f in ["save.rs", "sim_digest.rs", "works/save.rs", "works/state.rs", "handover/checkpoint/mod.rs"] {
        let text = std::fs::read_to_string(src.join(f)).unwrap();
        assert!(!text.contains("garland"), "{f} names garlands");
    }
}

// ── The plaque ───────────────────────────────────────────────────────

#[test]
fn a_plaque_line_caps_at_16_and_says_and_others() {
    let mut w = raised();
    let a = at(&w);
    assert!(w.works.grow(a, |r| {
        r.deeds.retain(|d| d.0 != 5);
        for k in 0..20u8 {
            r.deeds.push((5, 3, person([0x40 + k; 32])));
        }
    }));
    let lines = body(&w, None).lines;
    let line = lines.iter().find(|l| l.starts_with("At the raising")).expect("the line");
    assert_eq!(line.matches(names::A_TRAVELLER).count(), NAMES_A_LINE, "{line}");
    assert!(line.ends_with(AND_OTHERS), "{line}");
    let b = body(&w, None);
    assert_eq!(b.name, "The Lighthouse");
    assert_eq!(b.finished_day, Some(9));
    assert!(b.lines.iter().any(|l| l == plaque::OLD_BUILDERS));
    assert!(b.lines.iter().any(|l| l == "Ada and the hands of the village"), "a lesser Work: {:?}", b.lines);
    assert!(b.lines.iter().any(|l| l == "Laid the footing: Ada"), "{:?}", b.lines);
}

#[test]
fn a_washed_plaque_names_nobody() {
    let mut w = raised();
    let mut blob = crate::works::save::encode(&w.works.to_saved());
    crate::works::save::wash(&mut blob, crate::works::save::Boundary::Fork);
    let saved = crate::works::save::decode(blob.as_ref().unwrap()).unwrap();
    w.works.install(saved);
    let b = body(&w, Some(&person(A)));
    assert_eq!(b.lines, vec![plaque::OLD_BUILDERS.to_string(), plaque::RAISED_BY_THE_PEOPLE.to_string()]);
    assert!(b.thanks.is_empty() && b.offer.is_none());
}

/// The Ribbon funnel (plan §S9-8): `World::set_block` keeps its `works::plaque::ribbon_gone` line behind the Ribbon id
/// compare, the restore's reconcile keeps `works::plaque::reconcile`, and a Ribbon block is written by
/// `works::plaque::place_ribbon` alone among production files (never an item: no other path makes one).
#[test]
fn ribbon_lint_the_funnel_the_reconcile_and_the_one_writer() {
    let src = super::pace_lint::src_dir();
    let world = std::fs::read_to_string(src.join("world.rs")).unwrap();
    assert!(world.contains("if was == block::RIBBON && block != block::RIBBON && !self.works.is_empty() {\n            crate::works::plaque::ribbon_gone(self, (x, y, z));"), "World::set_block lost its Ribbon funnel");
    let save = std::fs::read_to_string(src.join("works/save.rs")).unwrap();
    assert!(save.contains("super::plaque::reconcile(world);"), "the restore lost its Ribbon line");
    let mut files = Vec::new();
    super::pace_lint::rust_files(&src, &mut files);
    for f in files {
        let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        if rel.starts_with("test_integration/") || rel.ends_with("_tests.rs") || rel.contains("/tests") || rel == "works/mod.rs" {
            continue;
        }
        for (n, line) in super::tick_determinism_lint::production_lines(&std::fs::read_to_string(&f).unwrap()) {
            if line.contains("block::RIBBON)") && line.contains("set_block") {
                assert_eq!(rel, "works/plaque.rs", "{rel}:{n} writes a Ribbon outside place_ribbon");
            }
        }
    }
}

// ── S9-9 carry-in ────────────────────────────────────────────────────

/// Review major 5 — the Work's row changing under an armed Ribbon (another seat's thanks) drops it: the arm is
/// bound to the revision its window was opened on.
#[test]
fn an_armed_ribbon_drops_when_the_works_row_changes() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let arm = {
        let _g = persona_bound::bound_as(1, Some(A));
        RibbonArm { holder: holder(&w, 0, 4), from: person(B) }
    };
    {
        let _g = persona_bound::bound_as(1, Some(A));
        assert!(arm.holds(&w, 0, 0, false), "armed");
    }
    assert_eq!(thank_as(&mut w, C, &person(B), 0), Ok(()), "another seat leaves a thanks: the row's rev moves");
    let _g = persona_bound::bound_as(1, Some(A));
    assert!(!arm.holds(&w, 0, 0, false), "the arm drops with the rev change");
}

/// Review major 4 — the Ribbon goes through the ordinary edit gate: a world that takes no edits from the seat
/// (Adventure) refuses it, and so does a track or a cable aimed at; nothing is written either way.
#[test]
fn a_ribbon_is_refused_in_adventure_and_on_a_track_or_cable() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let _g = persona_bound::bound_as(1, Some(A));
    let arm = RibbonArm { holder: holder(&w, 0, 1), from: person(B) };
    let adventure = plaque::RibbonEdit { edit: crate::play_mode::PlayMode::Adventure.can_edit_world(), ..gate(SPOT) };
    assert_eq!(plaque::place_ribbon(&mut w, 0, &arm, SPOT, adventure), Err(RibbonRefusal::NoEdit));
    for rail in [crate::rail::TRACK, block::CABLE] {
        w.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, rail);
        assert_eq!(plaque::place_ribbon(&mut w, 0, &arm, SPOT, gate(SPOT)), Err(RibbonRefusal::OnRail));
    }
    assert!(row(&w).ribbons.is_empty());
    assert_eq!(w.get_block(SPOT.0, SPOT.1, SPOT.2), block::AIR);
    w.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, block::COBBLESTONE);
    assert_eq!(plaque::place_ribbon(&mut w, 0, &arm, SPOT, gate(SPOT)), Ok(()));
}

/// Review minor 6 — two people with one label are told apart in the picker ("Bea (1)", "Bea (2)", deed order), and
/// the thanks picked through the picker's entry reaches the one picked.
#[test]
fn the_picker_tells_two_people_with_one_label_apart() {
    let mut w = raised();
    name(&mut w, C, "Bea");
    let offer = body(&w, Some(&person(A))).offer.unwrap();
    let labels: Vec<&str> = offer.to.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(labels, vec!["Bea (1)", "Bea (2)", names::A_HOME_PLAYER], "B laid the tower before C set a keystone");
    let i = labels.iter().position(|l| *l == "Bea (2)").unwrap();
    let crate::works_plaque_ui::PlaqueOutcome::Thank { to, part } = crate::works_plaque_ui::picked(&offer, i, 3) else { panic!("a thanks") };
    assert_eq!(thank_as(&mut w, A, &to, part), Ok(()));
    assert_eq!(row(&w).thanks[0].to, person(C), "the second Bea, as picked");
    let solo = body(&raised(), Some(&person(A))).offer.unwrap();
    assert!(solo.to.iter().all(|(_, l)| !l.contains('(')), "one person a label: no mark");
}

/// Review minor 7 — the reader refuses what the live writers never make: a second thanks from one giver, a Ribbon
/// row whose thanks does not exist, two Ribbons for one thanks.
#[test]
fn decode_refuses_a_second_thanks_from_one_giver_and_an_orphan_ribbon() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let good = row(&w);
    let check = |r: &SavedWork| {
        let blob = crate::works::save::encode(&crate::works::testing::field(vec![r.clone()])).unwrap();
        crate::works::save::decode(&blob).map(|_| ())
    };
    assert_eq!(check(&good), Ok(()));
    let mut twice = good.clone();
    twice.thanks.push(Thanks { from: person(B), to: person(C), part: 0, day: 13 });
    assert!(check(&twice).unwrap_err().contains("second thanks"), "two from B");
    let mut orphan = good.clone();
    orphan.ribbons.push((SPOT, person(C)));
    assert!(check(&orphan).unwrap_err().contains("Ribbon"), "C left no thanks");
    let mut two = good.clone();
    two.ribbons = vec![(SPOT, person(B)), ((SPOT.0 + 1, SPOT.1, SPOT.2), person(B))];
    assert!(check(&two).unwrap_err().contains("Ribbon"), "one Ribbon per thanks");
}

/// Review major 2 — the waiting-thanks light is drawn per viewport (an egui mark in the seat's own viewport), never
/// into the particle buffer every viewport shares; and seat 1's view of the plaque has no light for seat 0's thanks.
#[test]
fn the_waiting_thanks_light_is_the_recipients_viewport_only() {
    let src = include_str!("../works_plaque_game.rs");
    let body = &src[src.find("fn draw_plaque_lights").expect("the light")..];
    let body = &body[..body.find("\n    }\n").unwrap()];
    assert!(!body.contains("particles"), "no shared particle buffer");
    assert!(body.contains("viewport"), "drawn in the seat's viewport");
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let _g = persona_bound::bound_as(1, Some(A));
    let near = glam::Vec3::new(PLAQUE.0 as f32 + 0.5, PLAQUE.1 as f32, PLAQUE.2 as f32 + 2.0);
    assert_eq!(plaque::lights(&w, 0, near), vec![PLAQUE], "the recipient's seat");
    assert!(plaque::lights(&w, 1, near).is_empty(), "a second seat at the same spot: no light");
    let game = include_str!("../game_loop.rs");
    assert!(!game.contains("self.draw_plaque_lights(pidx);"), "not from the tick");
}

/// Review majors 3 and 5 — the client wiring: Escape drops seat 0's arm before its action is chosen; the Use branch
/// for an armed seat sits before every other Use arm and takes a Use at the sky; a seat's own windows drop its arm
/// (another seat's never: no shared opening counter in `RibbonArm::holds`); raising day queues a seat with another
/// window open and opens it with the Raise's reach.
#[test]
fn the_ribbon_and_raising_day_wiring() {
    let lib = include_str!("../lib.rs");
    let esc = lib.find("KeyCode::Escape => {").unwrap();
    let drop = lib[esc..].find("state.drop_armed_ribbon(0);").expect("Escape drops the arm") + esc;
    assert!(drop < lib[esc..].find("let esc_action").unwrap() + esc);
    let game = include_str!("../game_loop.rs");
    let armed = game.find("self.use_armed_ribbon(pidx, aimed);").expect("the armed Use");
    let fished = game.find("let mut fished = false;").unwrap();
    let fresh = game.find("let fresh_use = !self.shield_press").unwrap();
    let mob = game[fresh..].find("joined_mob_under_crosshair(pidx)").unwrap() + fresh;
    assert!(armed < fished && armed < game.find("if let Some(pos) = self.players[pidx].target_block {").unwrap());
    assert!(armed > fresh && armed < mob);
    let stone = include_str!("../works_game.rs");
    assert!(stone.contains("self.players[pidx].armed_ribbon = None;"), "the seat's stone window drops its arm");
    let pg = include_str!("../works_plaque_game.rs");
    assert!(pg.contains("raising_queue[pidx] = Some(cell)") && pg.contains("self.open_work_plaque_as(pidx, cell, true)"));
    assert!(pg.contains("if w.raising_day {"), "the raising-day reach");
    let arm = include_str!("../works/plaque.rs");
    let holds = &arm[arm.find("pub fn holds(&self").unwrap()..];
    assert!(!holds[..holds.find("\n    }").unwrap()].contains("opening"), "no shared opening counter");
}
