//! Tier 3 S2 step B5b — how standing shows (T §7.4), on the authority's own table: a local seat's
//! sign fires when a real day mark admits it and never on a first look, the villager's greeting
//! reads the Place that holds the villager and the member row of the seat, and the Hearth is found
//! in a real world. The pure rules are in `standing_show::tests`; the joined seat through a real
//! `RemoteClient` is in `places_state_joined`.

use super::places::FOUNDER;
use super::places_deeds::{day_mark, deed_world, guest, key_a, HEARTH};
use crate::authorship::AuthorKey;
use crate::block;
use crate::places::standing::note_feast;
use crate::standing_show::{
    find_hearth, greetings, local_member_of, local_place_of, table_rows, GreetSeat, Greeted, SignMemory, SIGN_LINE, TRAVELLER_LINE,
};
use glam::Vec3;

const PACE: u8 = 2;

fn seat_at(x: f32, name: &str) -> GreetSeat {
    GreetSeat { pos: Vec3::new(x, 65.0, 41.0), name: name.to_string() }
}

/// A local seat's sign, read off the authority's table across a real day mark: no sign on the first
/// look (a founder founding, a guest looking at a Place), one sign when the day mark admits a guest
/// the memory already knew as one, none again, and none for a fresh memory (a load or a reconnect)
/// that meets the same membership already true.
#[test]
fn a_local_seat_is_told_it_is_of_the_place_once_when_the_day_mark_admits_it() {
    let mut h = deed_world();
    h.server.world.places.standing_deeds = 1;
    let me = guest();
    let mut mine = SignMemory::default();
    let mut founder = SignMemory::default();

    assert!(mine.observe(table_rows(&h.server.world.places, &me)).is_empty(), "first look, a guest");
    assert!(founder.observe(table_rows(&h.server.world.places, &FOUNDER)).is_empty(), "first look, the founder: a member from the day it founded");

    // One deed (the operator's setting is 1) and the day mark: admitted.
    note_feast(&mut h.server.world, (46, 64, 46), &[(me.clone(), "Wren".into())]);
    assert!(mine.observe(table_rows(&h.server.world.places, &me)).is_empty(), "a deed is not standing: nothing yet");
    day_mark(&mut h, 1);
    assert!(h.server.world.places.places[&key_a()].members.contains_key(&me), "the day mark admitted it");
    let fired = mine.observe(table_rows(&h.server.world.places, &me));
    assert_eq!(fired, vec![key_a()], "one sign, for that Place");
    let hearth = h.server.world.places.places[&fired[0]].hearth;
    assert_eq!(hearth, Some(HEARTH), "and the table says where its Hearth is");
    assert!(mine.observe(table_rows(&h.server.world.places, &me)).is_empty(), "no second sign");
    day_mark(&mut h, 2);
    assert!(mine.observe(table_rows(&h.server.world.places, &me)).is_empty(), "nor after the next day mark");
    assert!(founder.observe(table_rows(&h.server.world.places, &FOUNDER)).is_empty(), "the founder never gets one");

    // A load or a reconnect: a new memory meets the membership already true. No toast.
    let mut after_load = SignMemory::default();
    assert!(after_load.observe(table_rows(&h.server.world.places, &me)).is_empty());
    // Another seat is not told about this one.
    let mut other = SignMemory::default();
    let other_key = AuthorKey::Local(1);
    other.observe(table_rows(&h.server.world.places, &other_key));
    assert!(other.observe(table_rows(&h.server.world.places, &other_key)).is_empty());
}

/// The greeting reads the authority's table: the Place is the one whose footprint holds the villager
/// (a villager in no Place, or in a Creative world, says nothing), and the member line goes to a seat
/// with a member row there while any other seat gets the traveller line.
#[test]
fn a_villager_greets_a_member_by_name_and_another_seat_as_a_traveller_from_the_table() {
    let mut h = deed_world();
    let places = &h.server.world.places;
    let in_a = (7u64, Vec3::new(45.0, 64.0, 41.0));
    let nowhere = (8u64, Vec3::new(45.0, 64.0, 300.0));
    let seats = [seat_at(41.0, "Wren"), seat_at(43.0, "Moss")];
    let who = [FOUNDER, AuthorKey::Local(1)];

    let mut g = Greeted::default();
    let said = greetings(
        &seats[..1],
        &[in_a, nowhere],
        |at| local_place_of(places, PACE, at),
        |i, place| local_member_of(places, &who[i], place),
        &mut g,
        3,
    );
    assert_eq!(said.iter().map(|s| (s.villager, s.line.as_str())).collect::<Vec<_>>(), [(7, "Good to see you, Wren.")], "the founder is of Place A; the villager outside every Place is silent");

    let mut g = Greeted::default();
    let said = greetings(&seats[1..], &[in_a], |at| local_place_of(places, PACE, at), |_, place| local_member_of(places, &who[1], place), &mut g, 3);
    assert_eq!(said[0].line, TRAVELLER_LINE, "seat 1 has no row there");

    // No pace or Creative: nothing is judged, so nothing greets.
    assert_eq!(local_place_of(places, 0, Vec3::new(45.0, 64.0, 41.0)), None, "no pace");
    h.server.world.places.creative = true;
    assert_eq!(local_place_of(&h.server.world.places, PACE, Vec3::new(45.0, 64.0, 41.0)), None, "Creative");
    assert_eq!(SIGN_LINE, "You are of this place now.");
}

/// A client that holds only a Place's view finds the Hearth in its own copy of the world.
#[test]
fn the_hearth_is_found_in_a_real_world_from_the_key_and_the_height() {
    let h = deed_world();
    let w = &h.server.world;
    assert_eq!(w.get_block(HEARTH.0, HEARTH.1, HEARTH.2), block::HEARTH);
    let place = &w.places.places[&key_a()];
    let found = find_hearth(place.key, HEARTH.1 as i16, |x, y, z| w.get_block(x, y, z) == block::HEARTH);
    assert_eq!(found, Some([HEARTH.0, HEARTH.1, HEARTH.2]));
    assert_eq!(find_hearth(place.key, HEARTH.1 as i16 + 3, |x, y, z| w.get_block(x, y, z) == block::HEARTH), None, "another height");
}
