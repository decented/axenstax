//! Tier 3 S1 step 5b — packet 82, `HearthView`, on a real `HostedServer` and a real
//! `RemoteClient` over the channel transport (T §11.3): the private view goes only to the player
//! who opened it and closes out of reach, a stale reply or `Close` is ignored, a refresh and a
//! change are answered at most once per 20 ticks, and the body a joiner is sent is the one
//! `places::standing::view_body` builds for a local seat with the same standing.

use super::places_joined::{cell_beside, founded_by_the_host, key_of, rig, settle, npub};
use super::push_joiner::Joiner;
use crate::authorship::AuthorKey;
use crate::hearth_wire::{HearthOp, HearthReply, HearthRequest};
use crate::hosted_server::HostedServer;
use crate::places::standing::{view_body, ViewInputs};
use crate::places::state::{Member, Place, PlaceKey, PlaceKind};
use crate::protocol::{self, PacketType};
use crate::remote_client::{build_join_request_guest, RemoteClient};
use crate::transport::{channel_pair, ChannelServerTransport, ServerTransport};

fn run(hs: &mut HostedServer, joiners: &mut [&mut Joiner], n: u32) {
    for _ in 0..n {
        for j in joiners.iter_mut() {
            j.ack();
        }
        hs.tick();
        for j in joiners.iter_mut() {
            j.take_in();
        }
    }
}

fn cell3(c: (i32, i32, i32)) -> [i32; 3] {
    [c.0, c.1, c.2]
}

fn member_row(day: u32) -> Member {
    Member { joined_seq: 1, joined_lived_day: day, last_name: String::new() }
}

#[test]
fn the_hearth_view_goes_only_to_the_player_who_opened_it_and_closes_out_of_reach() {
    let (_g, mut hs, mut a, slot_a) = rig("hv-private", true);
    let c = cell_beside(&hs, slot_a, 2, 0, 0);
    let cell = cell3(c);
    // The founder is the signed joiner A itself, so the roll names it by its handle.
    super::places::place_hearth(&mut hs.server.world, c, &AuthorKey::Npub(npub())).expect("A founds");
    let mut b = Joiner::join(&mut hs, 2, false);
    settle(&mut b, &mut hs);
    run(&mut hs, &mut [&mut a, &mut b], 25);

    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a, &mut b], 3);
    let body = a.rc.hearth_body().expect("A is shown its Hearth's window").clone();
    let handle = hs.server.players[slot_a].display_name.clone();
    assert!(!handle.is_empty());
    assert_eq!(body.member_names(), [handle], "the roll shows the founder by its roster name");
    assert!(body.you_are_member, "the founder is of its place");
    assert!(body.guests.as_slice().is_empty(), "no guests until S2");
    assert_eq!((a.rc.hearth_replies_seen(), b.rc.hearth_replies_seen()), (1, 0), "B was sent nothing");
    assert_eq!(a.rc.hearth_known(cell).map(|k| k.you_are_member), Some(true));

    // A change (a second member) is pushed once the 20 ticks since the last body have passed, and only to A.
    let key = key_of(c);
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(AuthorKey::Npub("npub1friend".into()), member_row(0));
    run(&mut hs, &mut [&mut a, &mut b], 5);
    assert_eq!(a.rc.hearth_replies_seen(), 1, "a change inside 20 ticks of the last body waits");
    run(&mut hs, &mut [&mut a, &mut b], 20);
    assert_eq!(a.rc.hearth_replies_seen(), 2, "then it is pushed once");
    assert_eq!(a.rc.hearth_body().map(|b| b.members.as_slice().len()), Some(2));
    run(&mut hs, &mut [&mut a, &mut b], 40);
    assert_eq!(a.rc.hearth_replies_seen(), 2, "and nothing more while nothing changes");
    assert_eq!(b.rc.hearth_replies_seen(), 0);

    // B asks for the same Hearth: its own view, A's is untouched.
    hs.server.players[b.slot].player.pos = hs.server.players[slot_a].player.pos;
    b.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a, &mut b], 3);
    assert_eq!(b.rc.hearth_body().map(|v| v.you_are_member), Some(false), "B is a guest of it");
    assert_eq!(a.rc.hearth_replies_seen(), 2);
    b.rc.close_hearth();
    run(&mut hs, &mut [&mut a, &mut b], 2);
    assert_eq!(hs.hearth_slot_for_test(b.slot).open_view(), None, "a Close ends it");

    // Out of reach: A is sent `None` once and the view ends.
    let at = hs.server.players[slot_a].player.pos;
    hs.server.players[slot_a].player.pos.y = at.y + 40.0;
    run(&mut hs, &mut [&mut a, &mut b], 2);
    assert_eq!(a.rc.hearth_open_cell(), None, "A's window is closed by the server");
    assert_eq!(hs.hearth_slot_for_test(slot_a).open_view(), None);
    assert_eq!(a.rc.hearth_replies_seen(), 3, "told once");
    run(&mut hs, &mut [&mut a, &mut b], 30);
    assert_eq!(a.rc.hearth_replies_seen(), 3, "and not again");

    // Back in reach, a new Open is a new view; a Hearth the place loses closes it, and so does death.
    hs.server.players[slot_a].player.pos = at;
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a, &mut b], 3);
    assert!(a.rc.hearth_body().is_some(), "reopened");
    assert_eq!(a.rc.hearth_open_incarnation(), Some(2), "the second view of this connection, a new number");
    hs.server.players[slot_a].combat.dead = true;
    run(&mut hs, &mut [&mut a, &mut b], 2);
    assert_eq!(a.rc.hearth_open_cell(), None, "dying closes it");
    hs.server.players[slot_a].combat.dead = false;
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a, &mut b], 3);
    assert!(a.rc.hearth_body().is_some());
    super::places::break_hearth(&mut hs.server.world, c, Some(&AuthorKey::Npub(npub())), true).expect("broken");
    run(&mut hs, &mut [&mut a, &mut b], 2);
    assert_eq!(a.rc.hearth_open_cell(), None, "a broken Hearth closes it");
    // A Hearth no standing Place names opens nothing.
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a, &mut b], 3);
    assert_eq!(a.rc.hearth_open_cell(), None, "answered None: there is no place to look at");
}

#[test]
fn a_stale_hearth_reply_or_close_is_ignored() {
    let (_g, mut hs, mut a, slot) = rig("hv-stale", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let cell = cell3(c);
    founded_by_the_host(&mut hs, c);
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a], 3);
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(a.rc.hearth_open_incarnation(), Some(2));
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), Some((cell, 2)), "a new Open closed the old view");
    let seen = a.rc.hearth_replies_seen();

    let raw = |a: &mut Joiner, op, incarnation| a.rc.send_hearth_request_for_test(&HearthRequest { hearth: cell, op, incarnation });
    // A Close of the old incarnation, a Refresh of it, and an Open that is not above the highest: all ignored.
    raw(&mut a, HearthOp::Close, 1);
    raw(&mut a, HearthOp::Refresh, 1);
    raw(&mut a, HearthOp::Open, 2);
    raw(&mut a, HearthOp::Open, 1);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), Some((cell, 2)), "the open view is untouched");
    assert_eq!(a.rc.hearth_replies_seen(), seen, "nothing was answered");
    // A Close for another Hearth names nothing either.
    a.rc.send_hearth_request_for_test(&HearthRequest { hearth: [cell[0] + 5, cell[1], cell[2]], op: HearthOp::Close, incarnation: 2 });
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), Some((cell, 2)));
    // The matching Close ends it, and its number is spent: that Open cannot be replayed.
    raw(&mut a, HearthOp::Close, 2);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), None);
    raw(&mut a, HearthOp::Open, 2);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), None, "an Open below the highest taken is ignored");
    assert_eq!(a.rc.hearth_replies_seen(), seen);
}

#[test]
fn a_refresh_is_answered_at_most_once_per_twenty_ticks() {
    let (_g, mut hs, mut a, slot) = rig("hv-refresh", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let cell = cell3(c);
    founded_by_the_host(&mut hs, c);
    // The Places step (every 20 ticks) changes a place's body (Life, asks), and a change is a push of its
    // own: this test is about Refresh alone, so the step is off.
    hs.server.world.pace = 0;
    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a], 3);
    let inc = a.rc.hearth_open_incarnation().unwrap();
    let seen = a.rc.hearth_replies_seen();
    let refresh = |a: &mut Joiner| a.rc.send_hearth_request_for_test(&HearthRequest { hearth: cell, op: HearthOp::Refresh, incarnation: inc });
    refresh(&mut a);
    refresh(&mut a);
    refresh(&mut a);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(a.rc.hearth_replies_seen(), seen + 1, "three Refreshes in one beat: one answer");
    run(&mut hs, &mut [&mut a], 20);
    refresh(&mut a);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(a.rc.hearth_replies_seen(), seen + 2, "the next beat answers again");
}

#[test]
fn a_reply_to_a_replaced_view_is_dropped_by_the_client() {
    let (srv, mut rc) = bare_client();
    let place = Place::new(PlaceKey::new(0, 0), PlaceKind::Hearth, 1);
    let body = view_body(&place, &ViewInputs { viewer: None, current_name: &|_| None, guests: Vec::new(), irrigated: false, standing_on: true });
    let cell = [3, 70, 4];
    rc.open_hearth(cell);
    rc.open_hearth(cell);
    assert_eq!(rc.hearth_open_incarnation(), Some(2));
    let reply = |incarnation, view| srv.send_to_client(&protocol::serialize_packet(PacketType::HearthView, &HearthReply { hearth: cell, incarnation, view }));
    reply(1, Some(body.clone()));
    rc.poll();
    assert!(rc.hearth_body().is_none(), "a reply to the replaced view is dropped");
    reply(2, Some(body.clone()));
    rc.poll();
    assert!(rc.hearth_body().is_some(), "the open view's own reply is shown");
    reply(1, None);
    rc.poll();
    assert!(rc.hearth_body().is_some(), "a close of the old incarnation does not close the new view");
    reply(2, None);
    rc.poll();
    assert_eq!(rc.hearth_open_cell(), None, "the server's close of this view does");
    reply(2, Some(body));
    rc.poll();
    assert!(rc.hearth_body().is_none(), "and a reply that arrives after it died is dropped");
}

#[test]
fn a_joiners_body_is_the_one_view_body_builds_for_a_local_seat_with_the_same_standing() {
    let (_g, mut hs, mut a, slot) = rig("hv-same", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, c);
    let me = AuthorKey::Npub(npub());
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(me.clone(), member_row(0));
    {
        // Something to show: a Turning rung, a risen one, an ask, a known Life that fell.
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.rungs[0] = crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
        p.rungs[1].progress = crate::places::state::HALF_FULL + 260_000_000;
        p.asks = [4, 7, 0];
        p.life_known = true;
        p.life = 100;
        p.was_alive = true;
    }
    a.rc.open_hearth(cell3(c));
    run(&mut hs, &mut [&mut a], 3);
    let received = a.rc.hearth_body().expect("a body").clone();
    let place = &hs.server.world.places.places[&key];
    let names = |k: &AuthorKey| hs.roster_name(k);
    let built = view_body(place, &ViewInputs { viewer: Some(&me), current_name: &names, guests: Vec::new(), irrigated: false, standing_on: true });
    assert_eq!(received, built, "the same body for the same Place and standing, with no packet needed");
    assert!(received.quiet_line && received.you_are_member);
    assert_eq!((received.materials[0], received.materials[1].1, received.asks), ((2, 0), 2, [4, 7, 0]));
}

fn bare_client() -> (ChannelServerTransport, RemoteClient) {
    let (srv, client) = channel_pair();
    let rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
    (srv, rc)
}

/// A synthetic `PlaceView` for a Place whose Hearth stands at height 70.
fn place_view(key: PlaceKey, incarnation: u32, stage: u8, village: bool, you_are_member: bool) -> crate::places_wire::PlaceView {
    crate::places_wire::PlaceView {
        cx: key.cx,
        cz: key.cz,
        incarnation,
        hearth_y: 70,
        stage,
        village,
        alive: true,
        plentiful: 0,
        free: 0,
        safe: false,
        fed: false,
        turning: 255,
        step: 0,
        you_are_member,
        asks: [0; 3],
        closed_asks: 0,
        works: [None; 4],
    }
}

fn tell(srv: &ChannelServerTransport, rc: &mut RemoteClient, seq: u32, full: bool, views: Vec<crate::places_wire::PlaceView>, gone: Vec<crate::places_wire::PlaceGone>) {
    srv.send_to_client(&protocol::serialize_packet(PacketType::PlaceState, &crate::places_wire::PlaceStatePacket { seq, full, places: views, gone }));
    rc.poll();
}

/// A village whose Hearth stands in a column beside its anchor: a joined client finds the Place that
/// contains the cell's column (not a key of that column) and asks to open the window; the authority
/// answers with the body.
#[test]
fn a_village_hearth_outside_its_anchor_column_opens_for_a_joiner() {
    let (_g, mut hs, mut a, slot) = rig("hv-village-outside", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let cell = cell3(c);
    let column = key_of(c);
    let anchor = PlaceKey::new(column.cx - 1, column.cz);
    let mut village = Place::new(anchor, PlaceKind::Village, 1);
    village.hearth = Some(c);
    hs.server.world.set_block(c.0, c.1, c.2, crate::block::HEARTH);
    hs.server.world.places.places.insert(anchor, village);
    run(&mut hs, &mut [&mut a], 30);
    assert!(a.rc.remote_places().view(column).is_none(), "no Place is keyed at the Hearth's own column");
    let (key, _, v) = a.rc.remote_places().live_at_column(column.cx, column.cz).expect("told of the village");
    assert_eq!((key, v.village), (anchor, true));
    assert!(crate::hearth_game::joined_hearth_named(a.rc.remote_places(), cell), "its Hearth is named by the Place that contains the column");
    assert!(!crate::hearth_game::joined_hearth_named(a.rc.remote_places(), [cell[0], cell[1] + 1, cell[2]]), "not at another height");

    a.rc.open_hearth(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert!(a.rc.hearth_body().is_some(), "the authority answers the window for the village's Hearth");
    assert!(a.rc.hearth_known(cell).is_some(), "and the client knows the place by the cell's column");
}

/// What a client keeps of a place from a Hearth view follows the Place: it is dropped when the map's
/// view of the key changes incarnation or the Place is gone, and a newer `PlaceState` wins.
#[test]
fn what_a_hearth_view_taught_the_client_follows_the_place_incarnation_and_newer_place_state() {
    use crate::hearth_wire::Known;
    use crate::places_wire::PlaceGone;
    let (srv, mut rc) = bare_client();
    let anchor = PlaceKey::new(0, 0);
    let cell = [19, 70, 4]; // column (1, 0): the village's Hearth is outside its anchor column
    tell(&srv, &mut rc, 1, true, vec![place_view(anchor, 5, 0, true, false)], vec![]);
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 0, you_are_member: false }), "from PlaceState alone");

    // A Hearth view says more (a member, a Camp): it is cached under the place's incarnation.
    let mut body = view_body(&Place::new(anchor, PlaceKind::Village, 5), &ViewInputs { viewer: None, current_name: &|_| None, guests: Vec::new(), irrigated: false, standing_on: true });
    (body.stage, body.you_are_member) = (1, true);
    rc.open_hearth(cell);
    srv.send_to_client(&protocol::serialize_packet(PacketType::HearthView, &HearthReply { hearth: cell, incarnation: 1, view: Some(body) }));
    rc.poll();
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 1, you_are_member: true }), "the view, still the newest word");
    rc.close_hearth();
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 1, you_are_member: true }), "kept after the window closes");

    // A newer PlaceState (the place reached Hamlet) wins over the older cached view.
    tell(&srv, &mut rc, 2, false, vec![place_view(anchor, 5, 2, true, true)], vec![]);
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 2, you_are_member: true }), "newer PlaceState data wins");

    // The Place is replaced (a new incarnation): nothing cached of the old one applies.
    rc.open_hearth(cell);
    let mut body = view_body(&Place::new(anchor, PlaceKind::Village, 5), &ViewInputs { viewer: None, current_name: &|_| None, guests: Vec::new(), irrigated: false, standing_on: true });
    (body.stage, body.you_are_member) = (3, true);
    srv.send_to_client(&protocol::serialize_packet(PacketType::HearthView, &HearthReply { hearth: cell, incarnation: 2, view: Some(body) }));
    rc.poll();
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 3, you_are_member: true }), "a fresh view of the same place");
    tell(&srv, &mut rc, 3, false, vec![place_view(anchor, 6, 0, true, false)], vec![]);
    assert_eq!(rc.hearth_known(cell), Some(Known { stage: 0, you_are_member: false }), "a new incarnation: the old knowledge is dropped");

    // The Place is gone: nothing is known of it.
    tell(&srv, &mut rc, 4, false, vec![], vec![PlaceGone { cx: 0, cz: 0, incarnation: 6 }]);
    assert_eq!(rc.hearth_known(cell), None, "a place that is gone answers nothing");
}

#[test]
fn aqueduct_help_reaches_an_unsigned_guest_and_leaves_the_open_hearth_when_the_giver_goes_quiet() {
    let (_g, mut hs, mut guest, slot) = rig("hv-water", false);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let place = founded_by_the_host(&mut hs, cell);
    let source = PlaceKey::new(place.cx + 16, place.cz - 16);
    let world = &mut hs.server.world;
    let stone = super::irrigation::neighbour(world, source, crate::works::state::SIZE_FULL);
    assert!(crate::works::irrigation::reaches(world, place));
    guest.rc.open_hearth(cell3(cell));
    run(&mut hs, &mut [&mut guest], 3);
    let wet = guest.rc.hearth_body().expect("the guest can read the Hearth");
    assert!(wet.irrigated);
    assert!(!wet.you_are_member && !wet.may_welcome);
    // Keep the same window open. Nobody has visited or joined the giver.
    hs.server.world.places.places.get_mut(&source).unwrap().life = 0;
    run(&mut hs, &mut [&mut guest], 44);
    assert!(!guest.rc.hearth_body().unwrap().irrigated);
    hs.server.world.places.places.get_mut(&source).unwrap().life = 800;
    run(&mut hs, &mut [&mut guest], 44);
    assert!(guest.rc.hearth_body().unwrap().irrigated);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::AIR);
    run(&mut hs, &mut [&mut guest], 44);
    assert!(!guest.rc.hearth_body().unwrap().irrigated);
}

#[test]
fn the_joiner_sees_the_same_full_store_and_wait_as_the_authority() {
    let (_g, mut hs, mut a, slot) = rig("hv-wait", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    founded_by_the_host(&mut hs, c);
    hs.server.world.pace = 3;
    let now = hs.server.tick_counter;
    let p = hs.server.world.places.places.get_mut(&key_of(c)).unwrap();
    p.life_known = true;
    p.life = 700;
    p.capacity[0] = 15;
    p.counted_tick = Some(now);
    p.stocked = true;
    p.waiting_for_time = true;
    p.asks = [0; 3];
    a.rc.open_hearth(cell3(c));
    run(&mut hs, &mut [&mut a], 3);
    let body = a.rc.hearth_body().unwrap();
    assert!(body.stocked && body.waiting_for_time && body.alive);
    hs.server.world.places.lived_ticks = 3_060_020;
    run(&mut hs, &mut [&mut a], 44);
    assert!(!a.rc.hearth_body().unwrap().waiting_for_time);
}
