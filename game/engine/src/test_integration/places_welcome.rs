//! Tier 3 S2 step B5a — the Welcome (T §7.3, §11.3) on the authority: the one guest rule
//! (`places::standing::guests_of`) and the one decision (`places::standing::welcome`) every path
//! asks, driven here with the candidates a `HostedServer` lists, the standalone seat list's shape
//! and a lending host's two local seats. The joined halves (Mirror and Strict, tokens, replay, the
//! owed-correction gate) are `hosted_server/c3d_welcome_tests.rs`.
//!
//! A welcome sets `welcomed` on the guest's pending row and admits nobody by itself; admission is the
//! day mark's (`deeds_needed`).

use super::places::{host, lived_days, place_hearth, FOUNDER};
use super::places_deeds::{build_walls, day_mark, deed_world, earned, guest, is_member, key_a, HEARTH};
use crate::authorship::AuthorKey;
use crate::hearth_wire::{GuestToken, MAX_GUESTS};
use crate::places::standing::{
    guests_of, standing_key, standing_on, view_body, welcome, welcome_row, Actor, Body, Candidate, ViewInputs, WelcomeRefused, DEED_BUILT, DEED_GAVE,
};
use crate::places::state::{Member, PlaceKey};
use glam::Vec3;

/// Eye of someone standing beside place A's Hearth ((40, 64, 40)).
const EYE: Vec3 = Vec3::new(41.5, 65.62, 41.5);
/// Where a body stands inside place A's footprint (x, z from -32 to 111).
const IN: Vec3 = Vec3::new(41.5, 65.0, 41.5);

fn npub(n: u8) -> AuthorKey {
    AuthorKey::Npub(format!("npub1welcome{n}"))
}

fn joiner(slot: u8, key: Option<AuthorKey>, name: &str, pos: Vec3) -> Candidate {
    Candidate { key, token: GuestToken::Joiner { slot, generation: 1 }, name: name.into(), pos, alive: true }
}

fn founder_actor() -> Actor {
    Actor { key: Some(FOUNDER), eye: EYE, joiner: false }
}

fn today() -> u32 {
    5
}

/// A candidate list of one guest `guest()` standing in the place, as an authority lists it.
fn one_guest() -> (Vec<Candidate>, GuestToken) {
    let c = joiner(3, Some(guest()), "Wren", IN);
    let token = c.token;
    (vec![c], token)
}

// ── The one guest rule ────────────────────────────────────────────────────────────────────────

/// The guest rule's one candidate, with the place's pending and member rows set up as the test needs.
fn listed(h: &crate::test_harness::TestHost, candidates: &[Candidate]) -> Vec<String> {
    guests_of(&h.server.world.places.places[&key_a()], candidates).into_iter().map(|g| g.name).collect()
}

/// Alive, in the footprint, with a standing key, not a member and not welcomed: a guest.
#[test]
fn a_living_unwelcomed_non_member_with_a_key_in_the_footprint_is_a_guest() {
    let h = deed_world();
    assert_eq!(listed(&h, &[joiner(0, Some(guest()), "Wren", IN)]), ["Wren"]);
}

#[test]
fn a_dead_body_is_no_guest() {
    let h = deed_world();
    let mut dead = joiner(4, Some(guest()), "Dead", IN);
    dead.alive = false;
    assert!(listed(&h, &[dead]).is_empty());
}

#[test]
fn a_body_with_no_standing_key_is_no_guest() {
    let h = deed_world();
    assert!(listed(&h, &[joiner(6, None, "Keyless", IN)]).is_empty());
}

#[test]
fn a_member_and_the_founder_are_no_guests() {
    let mut h = deed_world();
    h.server.world.places.places.get_mut(&key_a()).unwrap().members.insert(npub(1), Member { joined_seq: 5, joined_lived_day: 1, last_name: String::new() });
    assert!(listed(&h, &[joiner(1, Some(npub(1)), "Member", IN), joiner(7, Some(FOUNDER), "Founder", IN)]).is_empty());
}

#[test]
fn a_welcomed_guest_is_no_longer_listed() {
    let mut h = deed_world();
    welcome_row(h.server.world.places.places.get_mut(&key_a()).unwrap(), &npub(2), "Welcomed", today(), 1);
    assert!(listed(&h, &[joiner(2, Some(npub(2)), "Welcomed", IN)]).is_empty());
}

/// A guest welcomed in one place is still a guest of another place it stands in.
#[test]
fn a_welcome_in_one_place_does_not_unlist_a_guest_in_another() {
    let mut h = deed_world();
    let other_cell = (200, 64, 200);
    place_hearth(&mut h.server.world, other_cell, &AuthorKey::Local(1)).expect("a second place");
    let other = PlaceKey::new(12, 12);
    welcome_row(h.server.world.places.places.get_mut(&key_a()).unwrap(), &npub(2), "G", today(), 1);
    let at_other = Vec3::new(200.5, 65.0, 200.5);
    let in_other = guests_of(&h.server.world.places.places[&other], &[joiner(2, Some(npub(2)), "G", at_other)]);
    assert_eq!(in_other.len(), 1, "welcomed in A, still a guest of the other place");
}

/// The footprint is the place's 9 x 9 chunk columns: its edge column counts and the next does not.
#[test]
fn the_footprint_is_the_nine_by_nine_columns_of_the_place() {
    let h = deed_world();
    let place = &h.server.world.places.places[&key_a()];
    let at = |x: f32, z: f32| guests_of(place, &[joiner(0, Some(guest()), "g", Vec3::new(x, 65.0, z))]).len();
    assert_eq!(at(111.5, 111.5), 1, "the last block of the last column");
    assert_eq!(at(112.5, 40.5), 0, "one column past");
    assert_eq!(at(-31.5, -31.5), 1, "the first block of the first column (x = -32)");
    assert_eq!(at(-32.5, 40.5), 0, "one column before");
}

/// At most sixteen, sorted as the window sorts them (lower-cased name, then token).
#[test]
fn guests_are_held_to_sixteen_and_sorted_as_the_window_sorts_them() {
    let h = deed_world();
    let place = &h.server.world.places.places[&key_a()];
    let mut candidates: Vec<Candidate> =
        (0..(MAX_GUESTS as u8 + 4)).map(|i| joiner(i, Some(npub(i)), &format!("g{:02}", MAX_GUESTS as u8 + 3 - i), IN)).collect();
    candidates.push(joiner(40, Some(npub(40)), "ann", IN));
    candidates.push(joiner(41, Some(npub(41)), "Ann", IN));
    let guests = guests_of(place, &candidates);
    assert_eq!(guests.len(), MAX_GUESTS);
    let names: Vec<&str> = guests.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(&names[..2], ["ann", "Ann"], "lower-cased first, then by token (slot 40 before 41), as the window sorts them");
    assert!(names[2..].windows(2).all(|w| w[0] <= w[1]), "then alphabetical: {names:?}");
    let view = view_body(
        place,
        &ViewInputs { viewer: Some(&FOUNDER), current_name: &|_| None, guests: guests.iter().map(|g| (g.token, g.name.clone())).collect(), standing_on: true },
    );
    assert_eq!(view.guest_rows(), guests.iter().map(|g| (g.token, g.name.clone())).collect::<Vec<_>>(), "the view lists the same, in the same order");
}

// ── The one decision ──────────────────────────────────────────────────────────────────────────

/// A member's Welcome sets `welcomed` on a row it makes with nothing earned, today's `gave_day`, the
/// lived day for the 30-day drop and the guest's sanitised roster name.
#[test]
fn a_welcome_makes_the_guests_row_with_the_fields_the_spec_names() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    let lived = h.server.world.use_record.lived_day();
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Ok(()));
    let row = &h.server.world.places.places[&key_a()].pending[&guest()];
    assert!(row.welcomed);
    assert_eq!((row.earned, row.gave_net, row.gave_day, row.last_deed_lived_day, row.last_name.as_str()), (0, 0, today(), lived, "Wren"));
    assert!(!is_member(&h.server.world, &guest()), "a welcome admits nobody by itself");
}

/// A guest with a row keeps its timestamps and its earned kinds; only `welcomed` changes.
#[test]
fn a_welcome_keeps_an_existing_rows_timestamps() {
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 3);
    {
        let row = h.server.world.places.places.get_mut(&key_a()).unwrap().pending.get_mut(&guest()).unwrap();
        row.last_deed_lived_day = 2;
        row.earned = DEED_GAVE;
        row.gave_day = 1;
        row.gave_net = 2;
    }
    let before = h.server.world.places.places[&key_a()].pending[&guest()].clone();
    let (candidates, token) = one_guest();
    welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()).unwrap();
    let after = &h.server.world.places.places[&key_a()].pending[&guest()];
    assert!(after.welcomed);
    assert_eq!(
        (after.earned, after.gave_day, after.gave_net, after.last_deed_lived_day, &after.last_name),
        (before.earned, before.gave_day, before.gave_net, before.last_deed_lived_day, &before.last_name)
    );
}

/// A welcomed guest is no longer listed, so a second welcome of it is refused and changes nothing.
#[test]
fn a_second_welcome_of_the_same_guest_is_refused() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Ok(()));
    let after_first = h.server.world.places.places[&key_a()].pending[&guest()].clone();
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today() + 1), Err(WelcomeRefused));
    assert_eq!(h.server.world.places.places[&key_a()].pending[&guest()], after_first, "the second changed nothing");
    let place = &h.server.world.places.places[&key_a()];
    assert!(guests_of(place, &candidates).is_empty(), "and the window no longer lists the guest");
}

/// Refusals leave the table as it was.
fn assert_refused(h: &mut crate::test_harness::TestHost, cell: [i32; 3], actor: &Actor, token: GuestToken, candidates: &[Candidate], what: &str) {
    assert_eq!(welcome(&mut h.server.world, cell, actor, token, candidates, today()), Err(WelcomeRefused), "{what}");
    assert!(h.server.world.places.places[&key_a()].pending.is_empty(), "{what}: nothing was written");
}

#[test]
fn a_guest_welcoming_is_refused() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    assert_refused(&mut h, [40, 64, 40], &Actor { key: Some(npub(9)), eye: EYE, joiner: false }, token, &candidates, "a guest welcoming");
    assert_refused(&mut h, [40, 64, 40], &Actor { key: None, eye: EYE, joiner: true }, token, &candidates, "a body with no standing key");
}

#[test]
fn a_member_out_of_reach_is_refused_and_one_in_reach_lands() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    let far = Actor { key: Some(FOUNDER), eye: EYE + Vec3::new(0.0, 30.0, 0.0), joiner: false };
    assert_refused(&mut h, [40, 64, 40], &far, token, &candidates, "a member out of reach");
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Ok(()));
}

/// A joiner's reach is the server's, with its slack; a local seat's is the window's exact one.
#[test]
fn a_joiners_reach_has_the_servers_slack_and_a_local_seats_does_not() {
    // Find a distance in the slack band: out of the exact reach, inside the server's.
    let (candidates, token) = one_guest();
    let mut found = false;
    for tenth in 0..200 {
        let eye = Vec3::new(40.5, 64.5 + 1.0 + tenth as f32 / 10.0, 40.5);
        let exact = crate::container_window::container_in_reach(eye, [40, 64, 40]);
        let server = crate::container_window::container_in_server_reach(eye, [40, 64, 40]);
        if !exact && server {
            found = true;
            let mut h = deed_world();
            let local = Actor { key: Some(FOUNDER), eye, joiner: false };
            assert_refused(&mut h, [40, 64, 40], &local, token, &candidates, "a local seat at the slack distance");
            let joiner = Actor { key: Some(FOUNDER), eye, joiner: true };
            assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &joiner, token, &candidates, today()), Ok(()), "a joiner at the slack distance");
            break;
        }
    }
    assert!(found, "the slack band exists");
}

#[test]
fn a_cell_that_is_not_the_hearth_is_refused() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    assert_refused(&mut h, [41, 64, 40], &founder_actor(), token, &candidates, "a cell that is not the Hearth");
    assert_refused(&mut h, [90, 64, 90], &founder_actor(), token, &candidates, "a cell far from any Hearth");
}

#[test]
fn a_token_that_names_no_listed_guest_is_refused() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    let stale = GuestToken::Joiner { slot: 3, generation: 2 };
    assert_refused(&mut h, [40, 64, 40], &founder_actor(), stale, &candidates, "a token of another generation");
    assert_refused(&mut h, [40, 64, 40], &founder_actor(), GuestToken::Seat { seat: 3 }, &candidates, "a token of the other kind");
    assert_refused(&mut h, [40, 64, 40], &founder_actor(), GuestToken::Joiner { slot: 8, generation: 1 }, &candidates, "a token naming no body");
    let member_token = GuestToken::Joiner { slot: 0, generation: 1 };
    let mut with_member = candidates.clone();
    with_member.push(Candidate { key: Some(FOUNDER), token: member_token, name: "F".into(), pos: IN, alive: true });
    assert_refused(&mut h, [40, 64, 40], &founder_actor(), member_token, &with_member, "a member is no guest");
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Ok(()), "the right token lands");
}

/// A welcome is judged on a standing Place: where the Hearth block has gone, nothing lands.
#[test]
fn a_welcome_needs_the_hearth_to_stand() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    h.server.world.set_block(40, 64, 40, crate::block::AIR);
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Err(WelcomeRefused), "no Hearth block");
    assert!(h.server.world.places.places[&key_a()].pending.is_empty(), "nothing written");
    let mut h = deed_world();
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()), Ok(()), "the same call with the Hearth standing");
}

/// Standing off: no pace, or Creative.
fn standing_off(mode: &str, h: &mut crate::test_harness::TestHost) {
    match mode {
        "creative" => h.server.world.places.creative = true,
        _ => h.server.world.pace = 0,
    }
    assert!(!standing_on(&h.server.world), "{mode}");
}

/// Standing off (no pace, or Creative) refuses every welcome.
#[test]
fn creative_and_pace_zero_refuse_a_welcome() {
    for mode in ["creative", "pace 0"] {
        let mut h = deed_world();
        let (candidates, token) = one_guest();
        standing_off(mode, &mut h);
        assert_refused(&mut h, [40, 64, 40], &founder_actor(), token, &candidates, mode);
    }
}

/// With standing off the window's `may_welcome` is false for a member, with the guests still listed.
#[test]
fn may_welcome_is_false_in_creative_and_at_pace_zero() {
    for mode in ["creative", "pace 0"] {
        let mut h = deed_world();
        let (candidates, _) = one_guest();
        let view = |h: &crate::test_harness::TestHost| {
            let place = &h.server.world.places.places[&key_a()];
            let guests = guests_of(place, &candidates).into_iter().map(|g| (g.token, g.name)).collect();
            view_body(place, &ViewInputs { viewer: Some(&FOUNDER), current_name: &|_| None, guests, standing_on: standing_on(&h.server.world) })
        };
        let body = view(&h);
        assert!(body.may_welcome && !body.guests.as_slice().is_empty(), "{mode}: on first");
        standing_off(mode, &mut h);
        let body = view(&h);
        assert!(body.you_are_member && !body.guests.as_slice().is_empty(), "{mode}: the guests are still listed");
        assert!(!body.may_welcome, "{mode}: but may_welcome is false");
    }
}

// ── What a welcome is worth ───────────────────────────────────────────────────────────────────

/// A welcome alone never admits, even when one deed would be enough: admission is the day mark's.
/// With `standing_deeds` 1 a welcomed guest with no deed still needs one (never fewer than one).
#[test]
fn a_welcome_alone_never_admits_at_standing_deeds_one() {
    let mut h = deed_world();
    h.server.world.places.standing_deeds = 1;
    let (candidates, token) = one_guest();
    welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()).unwrap();
    day_mark(&mut h, 1);
    day_mark(&mut h, 2);
    assert!(!is_member(&h.server.world, &guest()), "a welcome is not a deed");
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "the row stays, welcomed, with nothing earned");
    assert!(h.server.world.places.places[&key_a()].pending[&guest()].welcomed);
}

/// A welcomed guest who earns one deed alone, Built, is admitted at the next day mark: a welcome
/// takes one deed off the two asked, never to none. The welcome is a real one, through the one
/// decision a member's window asks.
#[test]
fn a_welcomed_guest_earning_built_alone_is_admitted_at_the_next_day_mark() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()).unwrap();
    build_walls(&mut h.server.world, &guest(), 16);
    assert!(!is_member(&h.server.world, &guest()), "admission waits for the day mark");
    day_mark(&mut h, 1);
    assert_eq!(h.server.world.places.places.get(&key_a()).and_then(|p| p.members.get(&guest())).map(|m| m.last_name.as_str()), Some("Wren"), "admitted under the name the row kept");
    assert!(is_member(&h.server.world, &guest()), "one deed and a welcome");

    // The same one deed without the welcome is not enough.
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 16);
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_BUILT));
    assert!(!is_member(&h.server.world, &guest()), "one deed alone is not standing at the default two");
}

/// The 30-day drop counts from the day the welcomed row was made.
#[test]
fn a_welcome_rows_thirty_days_count_from_the_day_it_was_made() {
    let mut h = deed_world();
    let (candidates, token) = one_guest();
    welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), token, &candidates, today()).unwrap();
    day_mark(&mut h, 1);
    assert!(h.server.world.places.places[&key_a()].pending.contains_key(&guest()), "still there");
    lived_days(&mut h.server.world, 29);
    day_mark(&mut h, 2);
    assert!(h.server.world.places.places[&key_a()].pending.contains_key(&guest()), "29 days on: kept");
    lived_days(&mut h.server.world, 2);
    day_mark(&mut h, 3);
    assert!(!h.server.world.places.places[&key_a()].pending.contains_key(&guest()), "30 days from the day it was made: dropped");
}

// ── Local seats ───────────────────────────────────────────────────────────────────────────────

/// A standalone game lists its seats: `Seat { seat }` under `AuthorKey::Local(seat)`. Seat 0 (the
/// founder) welcomes seat 1, a guest, with the reach the Hearth window uses.
#[test]
fn a_local_seat_welcomes_another_seat_by_its_seat_token() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("the founder's Hearth");
    let seat = |n: u8, pos: Vec3| Candidate {
        key: standing_key(Body::Seat(n)),
        token: GuestToken::Seat { seat: n },
        name: String::new(),
        pos,
        alive: true,
    };
    let candidates = vec![seat(0, IN), seat(1, IN + Vec3::new(1.0, 0.0, 0.0))];
    let place = &h.server.world.places.places[&PlaceKey::new(2, 2)];
    let listed = guests_of(place, &candidates);
    assert_eq!(listed.iter().map(|g| (g.token, g.key.clone(), g.name.as_str())).collect::<Vec<_>>(), [(GuestToken::Seat { seat: 1 }, AuthorKey::Local(1), "a traveller")], "seat 1 is the guest, nameless");
    let seat1 = Actor { key: Some(AuthorKey::Local(1)), eye: EYE, joiner: false };
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &seat1, GuestToken::Seat { seat: 1 }, &candidates, today()), Err(WelcomeRefused), "a guest seat cannot welcome itself");
    assert_eq!(welcome(&mut h.server.world, [40, 64, 40], &founder_actor(), GuestToken::Seat { seat: 1 }, &candidates, today()), Ok(()));
    let row = &h.server.world.places.places[&PlaceKey::new(2, 2)].pending[&AuthorKey::Local(1)];
    assert!(row.welcomed);
    assert_eq!(row.last_name, "", "a seat with no roster name keeps none");
}

/// A lending host with two local seats and a joiner: the host's own window asks the server's
/// players, so seat 0 welcomes the second local seat, and a joiner guest, through the local call;
/// the reach is the window's, not the joiner's slack.
#[test]
fn a_host_seat_welcomes_a_second_local_seat_and_a_joiner_guest() {
    use super::lent_world::join_guest_lent;
    use crate::sim_lend::OwnedSimParts;
    use crate::hosted_server::RemoteTransport;
    let _g = crate::save::WorldsRootGuard::new("welcome-lent");
    let mut hs = crate::hosted_server::HostedServer::start(2, "welcome-lent".to_string(), 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("a two-seat host starts");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let mut host = OwnedSimParts::take_from(&mut hs);
    host.world.pace = 2;
    let (_client, slot) = join_guest_lent(&mut hs, &mut host, "Wren");
    // The joiner is signed in (as a real join would leave it) and stands with the two seats.
    let pk = [0x44u8; 32];
    hs.server.players[slot].verified_pubkey = Some(pk);
    let at = hs.server.players[0].player.pos;
    let cell = [at.x.floor() as i32 + 2, at.y.floor() as i32 - 1, at.z.floor() as i32];
    place_hearth(&mut host.world, (cell[0], cell[1], cell[2]), &AuthorKey::Local(0)).expect("seat 0 founds a place");
    for s in 1..hs.server.players.len() {
        hs.server.players[s].player.pos = at;
    }
    for _ in 0..3 {
        host.lend_tick(&mut hs);
    }
    assert!(hs.server.players[1].is_present_and_alive() && !hs.server.players[1].server_simulated, "seat 1 is a local seat");
    let candidates = hs.guest_candidates();
    let place = host.world.places.places.values().next().expect("the host's place");
    let listed = guests_of(place, &candidates);
    let npub = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    assert_eq!(
        listed.iter().map(|g| (g.token, g.key.clone())).collect::<Vec<_>>(),
        [
            (GuestToken::Seat { seat: 1 }, AuthorKey::Local(1)),
            (GuestToken::Joiner { slot: slot as u8, generation: hs.server.players[slot].attach_gen }, npub.clone()),
        ],
        "the second local seat (`Local(1)`, `Seat` 1) and the verified joiner are the guests; seat 0 is the founder"
    );
    let actor = Actor { key: Some(AuthorKey::Local(0)), eye: glam::Vec3::new(at.x, at.y + 1.62, at.z), joiner: false };
    for g in &listed {
        assert_eq!(welcome(&mut host.world, cell, &actor, g.token, &candidates, today()), Ok(()), "seat 0 welcomes {:?}", g.token);
    }
    let place = host.world.places.places.values().next().unwrap();
    assert!(place.pending[&AuthorKey::Local(1)].welcomed && place.pending[&npub].welcomed);
    assert!(guests_of(place, &candidates).is_empty(), "neither is listed again");
}

// ── B5b: the client's candidate source, both branches, without a window ───────────────────────

/// `GameState::hearth_guest_candidates` is `hearth_game::guest_candidates_for`. With a `HostedServer`
/// it is the server's players (the joiner is listed, under its npub and a `Joiner` token) and the
/// game's own seats are not asked; without one it is the game's own seats, `Seat` tokens under
/// `Local` keys, a dead one marked dead, and no name.
#[test]
fn the_clients_candidate_source_is_the_servers_players_with_a_server_and_its_own_seats_without() {
    use super::lent_world::join_guest_lent;
    use crate::hearth_game::guest_candidates_for;
    use crate::hosted_server::RemoteTransport;
    use crate::sim_lend::OwnedSimParts;
    let _g = crate::save::WorldsRootGuard::new("welcome-sources");
    let mut hs = crate::hosted_server::HostedServer::start(2, "welcome-sources".to_string(), 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("a two-seat host starts");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let mut host = OwnedSimParts::take_from(&mut hs);
    host.world.pace = 2;
    let (_client, slot) = join_guest_lent(&mut hs, &mut host, "Wren");
    let pk = [0x45u8; 32];
    hs.server.players[slot].verified_pubkey = Some(pk);
    for _ in 0..3 {
        host.lend_tick(&mut hs);
    }
    // The game's own seats, as the game would list them: placed far from every server body so a
    // wrong branch cannot pass by coincidence.
    let seats = [(Vec3::new(900.0, 70.0, 900.0), true), (Vec3::new(901.0, 70.0, 900.0), false)];

    let with_server = guest_candidates_for(Some(&hs), &seats);
    assert_eq!(with_server.len(), hs.guest_candidates().len(), "the server's list, whole");
    assert_eq!(
        with_server.iter().map(|c| (c.token, c.key.clone())).collect::<Vec<_>>(),
        hs.guest_candidates().iter().map(|c| (c.token, c.key.clone())).collect::<Vec<_>>()
    );
    let npub = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    assert!(
        with_server.iter().any(|c| c.token == (GuestToken::Joiner { slot: slot as u8, generation: hs.server.players[slot].attach_gen }) && c.key.as_ref() == Some(&npub)),
        "the verified joiner is a candidate"
    );
    assert!(with_server.iter().all(|c| c.pos.x < 800.0), "the game's own seat list was not asked");

    let alone = guest_candidates_for(None, &seats);
    assert_eq!(
        alone.iter().map(|c| (c.token, c.key.clone(), c.pos, c.alive, c.name.as_str())).collect::<Vec<_>>(),
        [
            (GuestToken::Seat { seat: 0 }, Some(AuthorKey::Local(0)), seats[0].0, true, ""),
            (GuestToken::Seat { seat: 1 }, Some(AuthorKey::Local(1)), seats[1].0, false, ""),
        ],
        "no server: its own seats, no names"
    );
    assert!(guest_candidates_for(None, &[]).is_empty());
}
