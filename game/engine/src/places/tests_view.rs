//! The Hearth window's body (T §11.3, §7.4): `standing::view_body`, the one function every path
//! builds it with.

use super::standing::{view_body, ViewInputs};
use super::state::{Member, Place, PlaceKey, PlaceKind, RungState, FULL, HALF_FULL};
use crate::authorship::AuthorKey;
use crate::hearth_wire::{GuestToken, MAX_GUESTS, MAX_MEMBERS, NAME_UNKNOWN, STATE_PLENTIFUL, STATE_SHORT, STATE_TURNING};

fn place() -> Place {
    Place::new(PlaceKey::new(0, 0), PlaceKind::Hearth, 1)
}

fn member(place: &mut Place, key: &str, last_name: &str) {
    let seq = place.next_seq;
    place.next_seq += 1;
    place.members.insert(
        AuthorKey::Npub(key.to_string()),
        Member { joined_seq: seq, joined_lived_day: 0, last_name: last_name.to_string() },
    );
}

fn inputs<'a>(viewer: Option<&'a AuthorKey>, names: &'a dyn Fn(&AuthorKey) -> Option<String>) -> ViewInputs<'a> {
    ViewInputs { viewer, current_name: names, guests: Vec::new(), irrigated: false, standing_on: true }
}

#[test]
fn the_roll_is_alphabetical_by_the_name_shown_and_falls_back_to_the_last_name_then_a_traveller() {
    let mut p = place();
    member(&mut p, "npub1a", "zed");
    member(&mut p, "npub1b", "");
    member(&mut p, "npub1c", "old name");
    member(&mut p, "npub1d", "Bea");
    let present = |k: &AuthorKey| (k == &AuthorKey::Npub("npub1c".into())).then(|| "Ann".to_string());
    let body = view_body(&p, &inputs(None, &present));
    assert_eq!(
        body.member_names(),
        ["a traveller", "Ann", "Bea", "zed"],
        "current roster name over the last name, an unseen member a traveller, alphabetical by what is shown"
    );
    assert!(!body.more_members);
    assert!(body.guests.as_slice().is_empty(), "S1 sends no guests");
    assert!(!body.may_welcome);
}

#[test]
fn every_name_is_sanitised_before_it_is_bounded() {
    let mut p = place();
    member(&mut p, "npub1a", "A\u{202E}da\u{0007}");
    member(&mut p, "npub1b", &"x".repeat(80));
    member(&mut p, "npub1c", "\u{200B}\u{202E}");
    member(&mut p, "npub1d", &"é".repeat(40));
    let body = view_body(&p, &inputs(None, &|_| None));
    let names = body.member_names();
    assert!(names.contains(&"Ada".to_string()), "bidi and control characters are gone: {names:?}");
    assert!(names.contains(&"x".repeat(32)), "cut at 32 characters");
    assert!(names.contains(&NAME_UNKNOWN.to_string()), "a name of nothing visible reads as unknown");
    assert!(names.contains(&"é".repeat(16)), "and at 32 bytes, on a character boundary: {names:?}");
    assert!(names.iter().all(|n| n.chars().count() <= 32 && n.len() <= 32));
}

#[test]
fn the_roll_holds_at_most_64_names_and_says_and_others_past_them() {
    let mut p = place();
    for i in 0..(MAX_MEMBERS + 6) {
        member(&mut p, &format!("npub1{i:03}"), &format!("m{i:03}"));
    }
    let body = view_body(&p, &inputs(None, &|_| None));
    assert_eq!(body.members.as_slice().len(), MAX_MEMBERS);
    assert!(body.more_members);
    assert_eq!(body.member_names()[0], "m000", "the first in alphabetical order, never by seniority");
    let mut exactly = place();
    for i in 0..MAX_MEMBERS {
        member(&mut exactly, &format!("npub1{i:03}"), &format!("m{i:03}"));
    }
    assert!(!view_body(&exactly, &inputs(None, &|_| None)).more_members, "64 is not more than 64");
}

#[test]
fn guests_are_named_sorted_and_held_to_sixteen_and_welcome_needs_a_member_and_a_guest() {
    let mut p = place();
    member(&mut p, "npub1me", "Me");
    let me = AuthorKey::Npub("npub1me".into());
    let guests: Vec<(GuestToken, String)> = (0..(MAX_GUESTS + 3))
        .map(|i| (GuestToken::Joiner { slot: i as u8, generation: 1 }, format!("g{i:02}")))
        .collect();
    let with = |viewer: Option<&AuthorKey>| {
        view_body(&p, &ViewInputs { viewer, current_name: &|_| None, guests: guests.clone(), irrigated: false, standing_on: true })
    };
    let as_member = with(Some(&me));
    assert_eq!(as_member.guests.as_slice().len(), MAX_GUESTS);
    assert!(as_member.you_are_member && as_member.may_welcome);
    assert_eq!(as_member.guest_rows()[0], (GuestToken::Joiner { slot: 0, generation: 1 }, "g00".to_string()));
    let as_guest = with(Some(&AuthorKey::Npub("npub1other".into())));
    assert!(!as_guest.you_are_member && !as_guest.may_welcome, "a guest cannot welcome");
    assert!(!with(None).you_are_member, "a viewer with no standing key is never a member");
}

#[test]
fn the_materials_say_short_turning_or_plentiful_with_a_step_only_when_turning() {
    let mut p = place();
    p.rungs[0] = RungState { progress: FULL, plentiful: true };
    p.rungs[1] = RungState { progress: HALF_FULL + 130_000_000, plentiful: false };
    p.rungs[2] = RungState { progress: 100, plentiful: false };
    let body = view_body(&p, &inputs(None, &|_| None));
    assert_eq!(body.materials[0], (STATE_PLENTIFUL, 0));
    assert_eq!(body.materials[1], (STATE_TURNING, 1), "step_of: one step in, never a progress value");
    assert_eq!(body.materials[2], (STATE_SHORT, 0));
    assert_eq!(body.stage, p.stage() as u8);
}

#[test]
fn the_quiet_line_is_set_only_after_the_place_was_alive_and_then_fell() {
    let mut p = place();
    let line = |p: &Place| view_body(p, &inputs(None, &|_| None)).quiet_line;
    assert!(!line(&p), "never measured");
    p.life_known = true;
    p.life = 300;
    assert!(!line(&p), "known and low, but never alive: it shows what it is short of");
    p.was_alive = true;
    assert!(line(&p), "alive once, and now below 450");
    p.life = 700;
    assert!(!line(&p), "alive again");
    assert!(view_body(&p, &inputs(None, &|_| None)).alive);
}
