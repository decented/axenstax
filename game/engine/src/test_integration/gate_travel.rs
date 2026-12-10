//! Tier 3 S12a step J3b-1 — riding a line out and home (D1, D2, D8, D9, D10).
//!
//! The departure check (`gate_travel::departure`) is asked of real state: the host's lent world and its real
//! `HostedServer` (the occupancy a joiner makes by joining), real household files on a temporary profile (the
//! G1 rig, records signed with local `Keys`) through `join_rules::Here`, and the book's rows. The crossing at
//! `Ready` is `join_rules::crossing_at_ready`, the function `GameState::land_online_join` calls for a
//! `via_gate` join. The Transit's rules are `gate_travel::Transit`'s, with the real `save::world_exists`.
//! The GameState glue (`gate_travel_game`) needs a device: its end-to-end tests are J3b-2's real rides.

use nostr::{Keys, PublicKey};

use super::gate_join::{build_arch, contact, join, known, persona_of, push, set_line, start_lent, OTHER, RIDER};
use crate::admin::test_rig::{now, Rig};
use crate::admin::Body;
use crate::capability::Limit;
use crate::comms::Tier;
use crate::contacts::{Contact, SignetBlocks};
use crate::gate_travel::{self, departure, HostSide, Refused, Transit};
use crate::gate_travel_game::host_side_of;
use crate::gates::{self, Cell};
use crate::join_rules::{self, Here};
use crate::save::WorldsRootGuard;

const BUFFER: Cell = (30, 120, -13);
/// The far host's runtime key, as its contact row holds it (`gate_join::contact`).
const FAR_RUNTIME: [u8; 32] = [0xC7; 32];

/// The host (`me`) on a machine with no admin, whose book is `book`.
fn open_here(name: &str, me: PublicKey, book: &[Contact]) -> Here {
    let mut rig = Rig::new(name);
    Here::of(rig.store.household().clone(), Some(me), book.to_vec(), now())
}

/// A side with nothing in the way: the player's own world, the arch laid out and working, nobody else here.
fn clear_side() -> HostSide {
    HostSide { own_world: true, layout_valid: true, working: true, moved: false, remote_connections: 0, screen_seats: 1 }
}

fn me() -> PublicKey {
    Keys::generate().public_key()
}

/// D10 [R1-15] — remote guests block the departing host, at the lamp and again at departure: alone, the lamp is
/// green; a guest who joins after it was drawn turns the departure red ("You're hosting. Others are here."),
/// read from the real hosted world's occupancy, with one screen seat (the guest alone is the cause).
#[test]
fn a_host_cannot_ride_out_from_under_their_guests() {
    let _g = WorldsRootGuard::new("gate-travel-guests");
    let (mut hs, mut host) = start_lent("gate-travel-guests");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kith)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, OTHER, &book);
    let far = persona_of(OTHER);
    let here = open_here("gate-travel-guests-house", me(), &book);
    let side = |hs: &crate::hosted_server::HostedServer, w: &crate::world::World| host_side_of(w, keystone, true, false, Some(hs), 1);

    assert_eq!(crate::gate_travel_game::remote_connections(Some(&hs)), 0, "the host's own seat is no remote guest");
    let lamp = departure(&side(&hs, &host.world), &far, &here, &book, &known());
    let drawn = lamp.expect("alone, with the arch laid out: the lamp is green");
    assert_eq!((drawn.destination, drawn.host_runtime), (far, FAR_RUNTIME), "the line's persona, its row's key");

    let (_guest, out) = join(&mut hs, &mut host, RIDER, 21, false);
    let _seated = out.seated();
    assert_eq!(crate::gate_travel_game::remote_connections(Some(&hs)), 1, "the guest is connected");
    assert_eq!(
        departure(&side(&hs, &host.world), &far, &here, &book, &known()),
        Err(Refused::Red(gate_travel::HOSTING_OTHERS)),
        "a guest who arrived after the lamp was drawn stops the departure"
    );
}

/// D10 [R1-15] — a second seat at this screen blocks the departing host, with nobody remote (a plain local
/// world: no hosted server): "Your guests on this screen would be left behind." One seat, the control, is green.
#[test]
fn a_second_screen_seat_blocks_the_host() {
    let mut w = crate::world::World::new();
    let keystone = build_arch(&mut w, BUFFER);
    let far_row = contact(OTHER, Tier::Kin);
    let far = far_row.pubkey;
    gates::set_line(&mut w, keystone, far).unwrap();
    let book = vec![far_row];
    let here = open_here("gate-travel-seats", me(), &book);
    for seats in [2, 3] {
        assert_eq!(
            departure(&host_side_of(&w, keystone, true, false, None, seats), &far, &here, &book, &known()),
            Err(Refused::Red(gate_travel::SCREEN_GUESTS)),
            "{seats} seats at this screen"
        );
    }
    assert!(departure(&host_side_of(&w, keystone, true, false, None, 1), &far, &here, &book, &known()).is_ok(), "alone");
}

/// D1, D2 — the lamp is red for a rider who does not know the host the line names: not in the book, a Ken
/// contact (the play rule), blocked in Signet, or Signet blocks that cannot be read (fail closed); and red
/// while their row holds no runtime key yet ("Visit them once by invite first"). Signed out it is red too. The
/// control: a Kith contact with a key is green, the key read from the CURRENT row (a rotated key, not a stale
/// one). Dark (not red) for a broken layout and an arch that is not the working one; no lamp at all where the
/// world is not the player's own (a joined world), and red for a world that has moved.
#[test]
fn the_lamp_is_red_for_a_rider_who_does_not_know_the_host() {
    let far = persona_of(OTHER);
    let red = |why| Err(Refused::Red(why));
    let ask = |book: &[Contact], blocks: &SignetBlocks| departure(&clear_side(), &far, &open_here("gate-travel-lamp", me(), book), book, blocks);

    assert_eq!(ask(&[], &known()), red(join_rules::HOST_NOT_A_FRIEND), "not in the book");
    assert_eq!(ask(&[contact(OTHER, Tier::Ken)], &known()), red(join_rules::HOST_NOT_A_FRIEND), "a Ken contact");
    let kith = vec![contact(OTHER, Tier::Kith)];
    assert_eq!(ask(&kith, &SignetBlocks::Known(vec![far])), red(join_rules::HOST_NOT_A_FRIEND), "blocked");
    assert_eq!(ask(&kith, &SignetBlocks::Unreadable), red(join_rules::HOST_NOT_A_FRIEND), "blocks unreadable");
    let mut no_key = contact(OTHER, Tier::Kith);
    no_key.runtime_pubkey = None;
    assert_eq!(ask(&[no_key], &known()), red(gate_travel::NO_KEY_YET), "no runtime key yet");
    let mut rotated = contact(OTHER, Tier::Kith);
    rotated.runtime_pubkey = Some([0xD4; 32]);
    let green = ask(&[rotated], &known()).expect("a Kith contact with a key: green");
    assert_eq!(green.host_runtime, [0xD4; 32], "the key from the current row");
    assert_eq!(green.display_name, "a pet name", "the host's own pet name, drawn only on this machine");

    let mut rig = Rig::new("gate-travel-lamp-out");
    let signed_out = Here::of(rig.store.household().clone(), None, kith.clone(), now());
    assert_eq!(departure(&clear_side(), &far, &signed_out, &kith, &known()), red(crate::online_prep::NOT_SIGNED_IN));
    let here = open_here("gate-travel-lamp-side", me(), &kith);
    let with = |side: HostSide| departure(&side, &far, &here, &kith, &known());
    assert_eq!(with(HostSide { layout_valid: false, ..clear_side() }), Err(Refused::Dark(gate_travel::NEEDS_RUN_UP)));
    assert_eq!(with(HostSide { working: false, ..clear_side() }), Err(Refused::Dark(gate_travel::ONE_LINE)));
    assert_eq!(with(HostSide { own_world: false, ..clear_side() }), Err(Refused::Off), "a joined world has no lamp of its own");
    assert_eq!(with(HostSide { moved: true, ..clear_side() }), red(gate_travel::WORLD_MOVED));
}

/// D1 [R1-6] — the crossing's whole check runs at the lamp and departure (`departure`) and again at `Ready`
/// (`crossing_at_ready`): a revoked household approval, railway travel switched off, or a sign-in that changed
/// since departure ends it. Railway travel off never ends an ordinary visit (its arm is the plain contact join).
#[test]
fn a_crossing_ends_when_approval_railway_or_signer_changes() {
    let mut rig = Rig::new("gate-travel-changes");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate().public_key();
    rig.add(&admin, Body::Approve { subject: child, contact: None }).unwrap();
    let far = persona_of(OTHER);
    let far_pk = PublicKey::from_slice(&far).unwrap();
    let approval = rig.signed(&admin, Body::Approve { subject: child, contact: Some(far_pk) });
    let approval_id = approval.id;
    rig.store.add_record(approval).unwrap();
    let book = vec![contact(OTHER, Tier::Kith)];
    let here = |rig: &mut Rig, g: u64| Here::of(rig.store.household().clone(), Some(child), book.clone(), now()).at_generation(g);

    let at_departure = here(&mut rig, 4);
    let left = departure(&clear_side(), &far, &at_departure, &book, &known()).expect("the crossing starts");
    assert_eq!(left.generation, 4, "it keeps the sign-in it was checked under");
    assert_eq!(join_rules::crossing_at_ready(4, far, far, &here(&mut rig, 4), &known()), Ok(join_rules::Arm::OnlineHost { host: far }));
    assert_eq!(
        join_rules::crossing_at_ready(4, far, far, &here(&mut rig, 5), &known()),
        Err(join_rules::SIGN_IN_CHANGED),
        "a signer changed since departure"
    );

    // Railway travel switched off for the child.
    let off: std::collections::BTreeSet<Limit> = [Limit::Railway].into_iter().collect();
    rig.add(&admin, Body::Limits { subject: Some(child), off, guests: None }).unwrap();
    let railway_off = here(&mut rig, 4);
    assert_eq!(departure(&clear_side(), &far, &railway_off, &book, &known()), Err(Refused::Red(join_rules::NO_RAILWAY)));
    assert_eq!(join_rules::crossing_at_ready(4, far, far, &railway_off, &known()), Err(join_rules::NO_RAILWAY), "at Ready");
    assert_eq!(join_rules::NO_RAILWAY, "Railway travel is switched off on this computer.");
    assert_eq!(
        join_rules::visit_refused(Some(join_rules::Arm::OnlineHost { host: far }), 4, false, &railway_off),
        None,
        "an ordinary visit (and the ride home) is not ended by it"
    );

    // The approval revoked (on a fresh rig, so railway travel is on).
    let mut rig2 = Rig::new("gate-travel-changes-2");
    rig2.claim(&admin).unwrap();
    rig2.add(&admin, Body::Approve { subject: child, contact: None }).unwrap();
    let approval = rig2.signed(&admin, Body::Approve { subject: child, contact: Some(far_pk) });
    let id2 = approval.id;
    rig2.store.add_record(approval).unwrap();
    assert!(departure(&clear_side(), &far, &here(&mut rig2, 4), &book, &known()).is_ok(), "control: approved");
    rig2.add(&admin, Body::Revoke { record: id2 }).unwrap();
    let revoked = here(&mut rig2, 4);
    assert_eq!(
        departure(&clear_side(), &far, &revoked, &book, &known()),
        Err(Refused::Red(crate::persona_gate::CONTACT_NEEDS_YES)),
        "at departure"
    );
    assert_eq!(join_rules::crossing_at_ready(4, far, far, &revoked, &known()), Err(crate::persona_gate::CONTACT_NEEDS_YES), "at Ready");
    let _ = approval_id;
}

/// D1 — at `Ready`, a crossing answered by a persona that is not the one the line names is refused, on an open
/// machine too, and a crossing has no handover exception (the ordinary contact join's continued-host arm does
/// not apply). The crossing's join asks the far host for a Gate arrival (`via_gate`); an ordinary contact
/// join never does.
#[test]
fn a_crossing_refused_when_the_answering_host_is_not_the_one_named() {
    let far = persona_of(OTHER);
    let sibling = persona_of(RIDER);
    let book = vec![contact(OTHER, Tier::Kith), contact(RIDER, Tier::Kin)];
    let here = open_here("gate-travel-sibling", me(), &book);
    assert_eq!(join_rules::crossing_at_ready(0, far, sibling, &here, &known()), Err(join_rules::NOT_WHO_YOU_CALLED));
    assert_eq!(join_rules::at_ready(Some(far), sibling, true, &here), Ok(()), "a handover lets an ordinary join through");
    assert_eq!(join_rules::crossing_at_ready(0, far, far, &here, &known()), Ok(join_rules::Arm::OnlineHost { host: far }), "control");

    let left = departure(&clear_side(), &far, &here, &book, &known()).unwrap();
    match left.intent() {
        crate::online_prep::OnlineIntent::Join { chosen_host, via_gate, bearer, invite, .. } => {
            assert_eq!((chosen_host, via_gate, bearer, invite.is_none()), (far, true, None, true));
        }
        other => panic!("a crossing is a contact join, got {other:?}"),
    }
}

fn transit(home: &str) -> Transit {
    Transit { persona: [1; 32], sign_in_generation: 7, far_host: [2; 32], home_world: Some(home.to_string()), came_from: None }
}

/// D8 — the way home is only this Transit's crossing: the same persona under the same sign-in, joined to the
/// host the line named, the home save there. `Ok` names the world left (the game then reopens it locally,
/// through the lobby's Load: no listener, no invite).
#[test]
fn the_way_home_reopens_the_world_left_without_hosting() {
    let t = transit("Home Hollow");
    let there = |_: &str| true;
    assert_eq!(t.way_home(Some([1; 32]), 7, Some([2; 32]), there), Ok("Home Hollow"));
    assert_eq!(t.way_home(Some([1; 32]), 7, Some([3; 32]), there), Err(gate_travel::IN_YOUR_LIST), "another host's world");
    assert_eq!(t.way_home(Some([1; 32]), 7, None, there), Err(gate_travel::IN_YOUR_LIST), "not joined");
    assert_eq!(t.way_home(Some([9; 32]), 7, Some([2; 32]), there), Err(gate_travel::IN_YOUR_LIST), "another persona");
    assert_eq!(t.way_home(Some([1; 32]), 8, Some([2; 32]), there), Err(gate_travel::IN_YOUR_LIST), "another sign-in");
}

/// D8 — a sign-out, a persona switch or a new sign-in ends the Transit; so does any join that is not its
/// crossing (an ordinary contact join, an invite, a server, even an ordinary join to the same host); the
/// crossing it made keeps it.
#[test]
fn transit_is_cleared_by_a_persona_switch_or_an_unrelated_visit() {
    let t = transit("Home Hollow");
    assert!(t.survives(Some([1; 32]), 7), "the rider, still signed in");
    assert!(!t.survives(Some([9; 32]), 7), "a persona switch");
    assert!(!t.survives(None, 7), "a sign-out");
    assert!(!t.survives(Some([1; 32]), 8), "a new sign-in, even of the same persona");
    assert!(t.kept_by_landing(true, Some([2; 32])), "the crossing it made (whoever answered: Go back stays)");
    assert!(!t.kept_by_landing(false, Some([2; 32])), "an ordinary join to the same host");
    assert!(!t.kept_by_landing(true, Some([3; 32])), "a crossing to somebody else");
    assert!(!t.kept_by_landing(true, None), "a join that named nobody");
}

/// D8 [R1-9] — a home world that is no longer there is never opened (the lobby's Load would make a fresh one):
/// the way home says the world is in the world list, read from the real save folder.
#[test]
fn a_missing_home_world_is_never_created_fresh() {
    let _g = WorldsRootGuard::new("gate-travel-missing-home");
    let t = transit("Gone Hollow");
    let rider = (Some([1; 32]), 7, Some([2; 32]));
    assert!(!crate::save::world_exists("Gone Hollow"));
    assert_eq!(t.way_home(rider.0, rider.1, rider.2, crate::save::world_exists), Err(gate_travel::IN_YOUR_LIST));
    let dir = crate::save::world_dir("Gone Hollow");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("world.dat"), b"saved").unwrap();
    assert_eq!(t.way_home(rider.0, rider.1, rider.2, crate::save::world_exists), Ok("Gone Hollow"), "control: saved");
}

/// D3 — a joiner's world has no lamp of its own (no host departure; S12d rides on by `joiner_departure`).
/// A joined player with no Transit who is told of a ride has no way home to take (the game says the world is in
/// the world list).
#[test]
fn a_joiner_cannot_ride_a_line_out() {
    let far = persona_of(OTHER);
    let book = vec![contact(OTHER, Tier::Kith)];
    let here = open_here("gate-travel-joiner", me(), &book);
    let joined = HostSide { own_world: false, ..clear_side() };
    assert_eq!(departure(&joined, &far, &here, &book, &known()), Err(Refused::Off));
    assert!(gates::line_for_rider(&crate::world::World::new(), Some(&far), &gates::LineContacts::default()).is_none());
}

/// S12d — a joiner rides on only where the line's tag matches a Kin or Kith row of its own book, with a runtime
/// key and the contact join's verdict: green for that contact (its own pet name, its key); red with "You don't
/// know anyone down this line." for no tag, a tag of a persona it does not hold, a Ken row (never searched) and
/// under another connection's salt; the host checks' refusals otherwise (no key yet, blocked, signed out).
#[test]
fn a_joiner_rides_on_only_to_a_contact_of_its_own() {
    let far = persona_of(OTHER);
    let salt = [0x3C; 32];
    let told = Some((salt, crate::gates_wire::dest_tag(&salt, &far)));
    let ask = |told, book: &[Contact], blocks: &SignetBlocks| {
        gate_travel::joiner_departure(told, &open_here("gate-travel-ride-on", me(), book), book, blocks)
    };
    let kith = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kith)];
    let on = ask(told, &kith, &known()).expect("a Kith contact with a key: green");
    assert_eq!((on.destination, on.host_runtime, on.display_name.as_str()), (far, FAR_RUNTIME, "a pet name"));
    let nobody = Err(gate_travel::NOBODY_DOWN_THE_LINE);
    assert_eq!(ask(None, &kith, &known()).map(|d| d.destination), nobody, "no tag told");
    assert_eq!(ask(told, &[contact(RIDER, Tier::Kin)], &known()).map(|d| d.destination), nobody, "not in the book");
    assert_eq!(ask(told, &[contact(OTHER, Tier::Ken)], &known()).map(|d| d.destination), nobody, "a Ken row");
    let other_salt = Some(([0x3D; 32], crate::gates_wire::dest_tag(&salt, &far)));
    assert_eq!(ask(other_salt, &kith, &known()).map(|d| d.destination), nobody, "another connection's salt");
    let mut no_key = contact(OTHER, Tier::Kith);
    no_key.runtime_pubkey = None;
    assert_eq!(ask(told, &[no_key], &known()).map(|d| d.destination), Err(gate_travel::NO_KEY_YET));
    assert_eq!(ask(told, &kith, &SignetBlocks::Known(vec![far])).map(|d| d.destination), Err(join_rules::HOST_NOT_A_FRIEND));
    let mut rig = Rig::new("gate-travel-ride-on-out");
    let signed_out = Here::of(rig.store.household().clone(), None, kith.clone(), now());
    assert_eq!(
        gate_travel::joiner_departure(told, &signed_out, &kith, &known()).map(|d| d.destination),
        Err(crate::online_prep::NOT_SIGNED_IN)
    );
    // Its Transit keeps no home world and names the host it came from.
    let t = on.joiner_transit(persona_of(RIDER));
    assert_eq!((t.home_world, t.came_from, t.far_host), (None, Some(persona_of(RIDER)), far));
}

/// J4 (D2, D10, spec B §5.3) — the host's own Signal Lamp shows the departure check: green when the host may
/// attempt the ride, red with any refusal (a guest on this screen here), dark for a layout that carries no
/// line and an arch that is not the working one, and nothing where the world is not the player's own.
#[test]
fn the_hosts_lamp_shows_the_departure_check() {
    use crate::gate_lamp::Look;
    let mut w = crate::world::World::new();
    let keystone = build_arch(&mut w, BUFFER);
    let far_row = contact(OTHER, Tier::Kin);
    let far = far_row.pubkey;
    gates::set_line(&mut w, keystone, far).unwrap();
    let book = vec![far_row];
    let here = open_here("gate-travel-look", me(), &book);
    let look = |side: HostSide| gate_travel::lamp_look(&departure(&side, &far, &here, &book, &known()));
    assert_eq!(look(host_side_of(&w, keystone, true, false, None, 1)), Some(Look::Green), "eligible: green");
    assert_eq!(look(host_side_of(&w, keystone, true, false, None, 2)), Some(Look::Red), "a guest on this screen: red");
    assert_eq!(look(host_side_of(&w, keystone, false, false, None, 1)), None, "not the player's own world: none");
    assert_eq!(look(HostSide { working: false, ..host_side_of(&w, keystone, true, false, None, 1) }), None, "not the working arch: dark");
    w.set_block(BUFFER.0, BUFFER.1, BUFFER.2, crate::block::STONE);
    assert_eq!(look(host_side_of(&w, keystone, true, false, None, 1)), None, "the layout broken: dark");
}

/// D9 (b2-4) — a crossing under way takes what is said for it as its reason, except "The line closed." itself
/// (the screen's own heading, never a reason under it): said after another reason, it leaves that one; said
/// alone, the crossing closes with no reason. A closed crossing takes nothing more.
#[test]
fn a_crossing_never_takes_the_line_closed_as_its_reason() {
    use gate_travel::{Crossing, LINE_CLOSED};
    let mut c = Crossing::Underway { to: "a pet name".into(), said: None };
    c.say(LINE_CLOSED);
    assert_eq!(c.closed(), Crossing::Closed { why: None }, "the heading alone is no reason");
    c.say(gates::NO_LINE);
    c.say(LINE_CLOSED);
    assert_eq!(c.closed(), Crossing::Closed { why: Some(gates::NO_LINE.to_string()) }, "the reason said before it stands");
    let mut shut = c.closed();
    shut.say(join_rules::SIGN_IN_CHANGED);
    assert_eq!(shut, Crossing::Closed { why: Some(gates::NO_LINE.to_string()) }, "a closed crossing takes nothing more");
}

/// S11b, S12a-05 — at `Ready` the crossing asks Signet's blocks as departure does (R-J1b-2: unreadable blocks
/// fail closed everywhere in S12a): with the far host's row only in the mirror (a visited host), unreadable
/// blocks or a block naming the far host refuse the crossing with the departure's line. The control: readable
/// blocks naming somebody else let it through.
#[test]
fn a_crossing_at_ready_asks_signet_blocks_as_departure_does() {
    let far = persona_of(OTHER);
    let book = vec![contact(OTHER, Tier::Kin)];
    let here = open_here("gate-travel-ready-blocks", me(), &book);
    let at_ready = |blocks: &SignetBlocks| join_rules::crossing_at_ready(0, far, far, &here, blocks);
    assert_eq!(at_ready(&SignetBlocks::Unreadable), Err(join_rules::HOST_NOT_A_FRIEND), "unreadable blocks fail closed");
    assert_eq!(at_ready(&SignetBlocks::Known(vec![far])), Err(join_rules::HOST_NOT_A_FRIEND), "the far host blocked");
    assert_eq!(
        departure(&clear_side(), &far, &here, &book, &SignetBlocks::Unreadable),
        Err(Refused::Red(join_rules::HOST_NOT_A_FRIEND)),
        "the same line as departure"
    );
    assert_eq!(
        at_ready(&SignetBlocks::Known(vec![persona_of(RIDER)])),
        Ok(join_rules::Arm::OnlineHost { host: far }),
        "control: readable blocks naming somebody else"
    );
}

/// S12d fix round 1 (review major: an onward Transit hid or deleted a saved way home) — a home line saved by
/// an earlier ride out to host B survives a joiner's crossing to B, whether it lands or is closed, and the way
/// home still finds it: a joiner's Transit (no home world) owns no row (a Close spends nothing), ends when it
/// lands, and never stands in for the disk's line. The control: the host's own crossing owns its row.
#[test]
fn a_saved_home_line_survives_a_joiners_crossing() {
    let dir = std::env::temp_dir().join(format!("axenstax-gate-travel-onward-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("home_lines.json");
    let (me, b, a) = ([1u8; 32], [2u8; 32], [3u8; 32]);
    let line = crate::home_lines::HomeLine { world: "home".into(), created_at: "2026-12-10T00:00:00Z".into(), seed: 7 };
    crate::home_lines::keep_at(&path, &b, &line).unwrap();
    // S12e: that earlier crossing landed in B, so its row is a way home on disk.
    crate::home_lines::land_at(&path, &b, &line).unwrap();
    let saved = crate::home_lines::Kept { path: path.clone(), far: b, line: line.clone() };
    // J, joined to A, rides A's line on to B: the same far host as the saved line.
    let onward = Transit { persona: me, sign_in_generation: 4, far_host: b, home_world: None, came_from: Some(a) };

    // Failure: Close spends only a row this crossing owns. It owns none.
    assert!(!onward.owns_row(&saved, Some(&path)), "a joiner's crossing wrote no home line");
    if onward.owns_row(&saved, Some(&path)) {
        saved.spend();
    }
    assert_eq!(crate::home_lines::home_at(&path, &b).map(|l| l.world), Some("home".into()), "kept after a failed crossing");

    // Success: it ends on landing, and in memory it is no way home, so the way home reads the disk.
    assert!(onward.ends_on_arrival() && !onward.leads_home());
    assert_eq!(onward.way_home(Some(me), 4, Some(b), |_| true), Err(gate_travel::IN_YOUR_LIST), "never the way home itself");
    let from_disk = crate::home_lines::home_at(&path, &b).expect("the way home still finds the saved line");
    let home = Transit { home_world: Some(from_disk.world.clone()), came_from: None, ..onward.clone() };
    assert_eq!(home.way_home(Some(me), 4, Some(b), |_| true), Ok("home"));

    // Control: the host's own crossing to B owns the row its ride out wrote (and only in its own file).
    assert!(home.owns_row(&saved, Some(&path)) && home.leads_home() && !home.ends_on_arrival());
    assert!(!home.owns_row(&saved, Some(&dir.join("other.json"))), "another persona's file");
    let _ = std::fs::remove_dir_all(&dir);
}
