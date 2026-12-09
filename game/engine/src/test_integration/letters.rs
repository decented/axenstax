//! Tier 3 S13 — letters at the Gate (B §5.6, decision 09 option A): a letter holder counts on the host's line
//! list, so a line may name them (D13) and their Gate join is seated (D6); a torn-up letter refuses the next
//! Gate join at once, before any push; a blocked holder, or one the household has not approved, counts for
//! nothing. The online door's half (`AdmitReason::ByLetter`) is `online_host`'s and `online_admission`'s.

use super::gate_join::{build_arch, contact, join, known, persona_of, push, start_lent, OTHER, RIDER};
use crate::comms::Tier;
use crate::gates::{self, Cell, LineContacts, LineRefusal};
use crate::hosted_server::HostedServer;
use crate::online_admission::Approvals;
use crate::save::WorldsRootGuard;

const HOST_SEAT: gates::Seat = gates::Seat { slot: 0, local_seats: 1 };
const BUFFER: Cell = (30, 120, -13);

fn letters_path(hs: &HostedServer) -> std::path::PathBuf {
    crate::letters::path_for_world(&hs.server.world_name)
}

fn write_letter(hs: &HostedServer, secret: [u8; 32]) {
    let now = crate::letters::now_secs();
    crate::letters::change(&letters_path(hs), |l| l.write(&persona_of(secret), "Carol", now)).unwrap();
}

fn tear_up(hs: &HostedServer, secret: [u8; 32]) {
    let now = crate::letters::now_secs();
    crate::letters::change(&letters_path(hs), |l| {
        l.tear_up(&persona_of(secret), now);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_letter_holder_rides_in_on_a_line_that_names_them_until_it_is_torn_up() {
    let _g = WorldsRootGuard::new("letters-gate");
    let (mut hs, mut host) = start_lent("letters-gate");
    let keystone = build_arch(&mut host.world, BUFFER);
    // The rider is not the host's contact.
    let book = vec![contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    let rider = persona_of(RIDER);
    let set = |w: &mut crate::world::World, letters: &[[u8; 32]]| {
        crate::gates_host::set_line_with_letters(w, HOST_SEAT, keystone, &rider, &book, &[], &Approvals::NotNeeded, letters)
    };
    assert_eq!(set(&mut host.world, &[]), Err(LineRefusal::NotAContact), "no letter: no line to them");
    let (_c, out) = join(&mut hs, &mut host, RIDER, 31, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "and no Gate join");

    write_letter(&hs, RIDER);
    let holders = crate::letters::holders_at(&letters_path(&hs), crate::letters::now_secs());
    assert_eq!(holders, vec![rider]);
    set(&mut host.world, &holders).expect("a letter holder may be named by a line");
    // The game loop's push reads the letter; the host's files read now are its book (contacts) plus the letters
    // file read now, through the same rule (`with_letters`), as the production reader does.
    crate::game_loop::push_book_to_hosted_world_with(None, Some(&mut hs), &book, &known(), &Approvals::NotNeeded);
    assert!(hs.line_contacts_for_test().holds(&rider), "the push put the holder on the line list");
    let contacts_only = crate::gates_host::line_contacts(&book, &[], &Approvals::NotNeeded);
    let blocked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<[u8; 32]>::new()));
    let reader_blocks = blocked.clone();
    hs.set_line_reader_for_test(Box::new(move |_, letters| {
        crate::gates_host::with_letters(&contacts_only, letters, &reader_blocks.lock().unwrap(), &Approvals::NotNeeded)
    }));

    // A block in the host's files counts at once, before any push (review, Codex major).
    blocked.lock().unwrap().push(rider);
    let (_c, out) = join(&mut hs, &mut host, RIDER, 34, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "a block beats a letter at once");
    blocked.lock().unwrap().clear();

    let (c, out) = join(&mut hs, &mut host, RIDER, 32, true);
    let _ = out.seated();
    drop(c);
    host.lend_tick(&mut hs);
    host.lend_tick(&mut hs);

    // Torn up: the next Gate join is refused at once, with no push between.
    tear_up(&hs, RIDER);
    let (_c, out) = join(&mut hs, &mut host, RIDER, 33, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "a torn-up letter carries nobody");
}

#[test]
fn a_blocked_or_unapproved_holder_is_not_on_the_line_list() {
    let carol = persona_of(RIDER);
    let none = LineContacts::default();
    let with = |blocked: &[[u8; 32]], approvals: &Approvals| crate::gates_host::with_letters(&none, &[carol], blocked, approvals);
    assert!(with(&[], &Approvals::NotNeeded).holds(&carol));
    assert!(!with(&[carol], &Approvals::NotNeeded).holds(&carol), "a block beats a letter");
    assert!(
        !with(&[], &Approvals::Needed { switch_on: true, approved: vec![] }).holds(&carol),
        "on an administered machine the admin must have approved the persona, as for an invite"
    );
    assert!(with(&[], &Approvals::Needed { switch_on: true, approved: vec![carol] }).holds(&carol));
}
