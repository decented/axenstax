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
    plaque::place_ribbon(w, 0, &arm, cell, false)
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
fn home_unbound_and_someone_cannot_be_thanked() {
    let mut w = raised();
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.deeds.push((5, 3, WorkKey::Someone))));
    let offer = body(&w, Some(&person(A))).offer.expect("A may thank");
    let to: Vec<&WorkKey> = offer.to.iter().map(|(k, _)| k).collect();
    assert_eq!(to, vec![&person(B), &person(C)], "only persons on the deed list, not the viewer");
    // The unbound home credit itself may give one (it is a participant on the list), to a person.
    let h = holder(&w, 1, 2);
    assert_eq!(plaque::thank(&mut w, 1, &h, &person(C), 3, 12, || None), Ok(()));
    assert_eq!(row(&w).thanks[0].from, WorkKey::Home);
    // On a world owned by D, B acting binds nothing: the home credit stays unbound and cannot be thanked.
    {
        let _g = persona_bound::bound_as(1, Some(B));
        for to in [WorkKey::Home, WorkKey::Someone] {
            let h = holder(&w, 0, 3);
            let owner = || Some(super::works_build::npub(D));
            assert_eq!(plaque::thank(&mut w, 0, &h, &to, 0, 12, owner), Err(ThanksRefusal::NotThankable));
        }
    }
    assert_eq!(row(&w).home_as, None);
    assert_eq!(row(&w).thanks.len(), 1);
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
    assert_eq!(offer.to.len(), 2, "two keys, two entries");
    assert!(offer.to.iter().all(|(_, l)| l == "Bea"));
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
    assert!(plaque::lights(&w, 1, near).is_empty(), "seat 1 is the home credit, not A");
}

#[test]
fn an_armed_ribbon_drops_on_a_quick_sign_out_and_back_as_a() {
    let mut w = raised();
    assert_eq!(thank_as(&mut w, B, &person(A), 1), Ok(()));
    let _g = persona_bound::bound_as(1, Some(A));
    let arm = RibbonArm { holder: holder(&w, 0, 7), from: person(B) };
    assert!(arm.holds(&w, 0, 0, false, 7));
    persona_bound::rebind(2, None);
    persona_bound::rebind(3, Some(A));
    assert!(!arm.holds(&w, 0, 0, false, 7), "a new sign-in, even as A, drops it");
    assert_eq!(plaque::place_ribbon(&mut w, 0, &arm, SPOT, false), Err(RibbonRefusal::SignedIn));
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
    assert!(arm.holds(&w, 0, 0, false, 4), "armed");
    assert!(!arm.holds(&w, 0, 0, true, 4), "death");
    assert!(!arm.holds(&w, 0, 1, false, 4), "a world change or exit (a new visit)");
    assert!(!arm.holds(&w, 0, 0, false, 5), "the plaque opened again in the same frame");
    // The thanks it was armed with is no longer the seat's to hang (B's thanks gone with a wash).
    let a = at(&w);
    assert!(w.works.grow(a, |r| r.thanks.clear()));
    assert!(!arm.holds(&w, 0, 0, false, 4), "the thanks is gone");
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
    let mut at_row = 1;
    'fill: while at_row < w.works.len() {
        while w.works.get(at_row).unwrap().ribbons.len() < crate::works::state::MAX_RIBBONS {
            let i = w.works.get(at_row).unwrap().ribbons.len() as i32;
            if w.works.append(at_row, |r| r.ribbons.push(((i, BASE, 0), person(D)))).is_err() {
                break 'fill;
            }
        }
        at_row += 1;
    }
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
    // No saved, checkpointed, sent or digested path names them.
    let src = super::pace_lint::src_dir();
    for f in ["save.rs", "sim_digest.rs", "protocol.rs", "works/save.rs", "works/state.rs", "handover/checkpoint/mod.rs"] {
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
