//! Tier 3 S1 step 5a — packet 80, `PlaceState`, and what a joined client does with it
//! (T §11.3): a real `HostedServer` and a real `RemoteClient` over the channel transport for the
//! authority's half (the snapshot, changes, `gone`, what a view carries, the lend window), a bare
//! channel pair for the client's map rule fed packets out of order, and the keyless client rule
//! (T §3.1) with the authority's refusal behind it. The Strict half of the keyless rule is
//! `hosted_server/c3d_places_tests.rs`.

use super::places_joined::{cell_beside, edit, founded_by_the_host, key_of, rig, settle, wire};
use super::push_joiner::Joiner;
use crate::authorship::AuthorKey;
use crate::block;
use crate::hosted_server::HostedServer;
use crate::places::state::{Member, PlaceKey, PlaceKind, Rung, RungState};
use crate::places_wire::{view_of, PlaceGone, PlaceStatePacket, PlaceView, NO_TURNING};
use crate::protocol::{self, PacketType};
use crate::remote_client::{build_join_request_guest, RemoteClient};
use crate::save::WorldsRootGuard;
use crate::transport::{channel_pair, ChannelServerTransport, ServerTransport};

/// Both joiners acknowledge, the server ticks, both take in: `n` ticks.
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

fn live(j: &Joiner, key: PlaceKey) -> Option<(u32, PlaceView)> {
    j.rc.remote_places().view(key).map(|(inc, v)| (inc, *v))
}

// ── The authority's half ─────────────────────────────────────────────

#[test]
fn place_state_sends_a_full_snapshot_on_join_and_gone_when_a_place_is_forgotten() {
    let (_g, mut hs, mut a, slot_a) = rig("snap", true);
    let cell = cell_beside(&hs, slot_a, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;
    // A view carries the Place's asks (protocol 105), which its first recount sets on the first Places
    // step; a view that differs by its asks is sent again on the next beat. That recount comes before B
    // joins, so B's snapshot holds the Place as it stands and nothing changes after it.
    run(&mut hs, &mut [&mut a], 25);
    assert!(hs.server.world.places.places[&key].counted_tick.is_some(), "recounted before B joins");

    // A second joiner: its connection's first PlaceState is the full snapshot, with the place in it.
    let mut b = Joiner::join(&mut hs, 2, false);
    settle(&mut b, &mut hs);
    let slot_b = b.slot;
    run(&mut hs, &mut [&mut a, &mut b], 25);
    let (inc, v) = live(&b, key).expect("the place is in B's snapshot");
    assert_eq!(hs.place_sent_for_test(slot_b).last_seq(), 1, "one delivery so far: the snapshot, with the place in it");
    assert_eq!((inc, v.incarnation, v.hearth_y, v.you_are_member), (incarnation, incarnation, cell.1 as i16, false));
    assert!(!b.rc.remote_places().is_waiting(), "B took its snapshot");
    assert_eq!(b.rc.remote_places().floor(), 1, "the snapshot is the first packet of the connection");
    // A was already in: it was told as a change, after its own (empty) snapshot, under its own seq.
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation));
    assert_eq!(a.rc.remote_places().floor(), 1);
    assert!(hs.place_sent_for_test(slot_a).last_seq() >= 2, "a change is another delivery");

    // Forgotten: both are told `gone` once, under the incarnation they were told.
    hs.server.world.places.places.remove(&key);
    run(&mut hs, &mut [&mut a, &mut b], 30);
    for (who, j, slot) in [("A", &a, slot_a), ("B", &b, slot_b)] {
        assert_eq!(live(j, key), None, "{who}: the place stops answering");
        let (inc, seq) = j.rc.remote_places().tombstone(key).unwrap_or_else(|| panic!("{who}: a tombstone"));
        assert_eq!(inc, incarnation, "{who}: under the told incarnation");
        assert_eq!(seq, hs.place_sent_for_test(slot).last_seq(), "{who}: it was the last delivery, and sent once");
    }
    assert_eq!(hs.place_sent_for_test(slot_a).told_len(), 0);
}

#[test]
fn a_place_founded_again_at_the_same_key_replaces_the_old_one_on_the_joiner() {
    let (_g, mut hs, mut a, slot) = rig("again", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let first = hs.server.world.places.places[&key].incarnation;
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(first));
    // Forgotten, then founded again at the same key: a new, larger incarnation.
    hs.server.world.places.places.remove(&key);
    run(&mut hs, &mut [&mut a], 30);
    assert!(a.rc.remote_places().tombstone(key).is_some());
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
    founded_by_the_host(&mut hs, cell);
    let second = hs.server.world.places.places[&key].incarnation;
    assert!(second > first, "a new incarnation");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(second), "the joiner shows the new one");
    assert_eq!(a.rc.remote_places().tombstone(key), None, "and holds no tombstone for the key");

    // The map rule alone, fed a delayed view of the old incarnation (a bare pair, packets by hand).
    let (srv, mut rc) = bare_client();
    send(&srv, 1, true, vec![view(key, 1, 1)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(key, 1)]);
    send(&srv, 3, false, vec![view(key, 2, 2)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((2, 2)));
    send(&srv, 2, false, vec![view(key, 1, 7)], vec![]); // delayed, lower seq
    send(&srv, 9, false, vec![view(key, 1, 8)], vec![]); // even a higher seq: a lower incarnation loses
    send(&srv, 9, false, vec![], vec![gone(key, 1)]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((2, 2)), "the old incarnation never replaces the new one");
}

#[test]
fn a_removed_then_restored_place_is_told_again_with_the_same_incarnation() {
    // The authority: a removed Place is `gone`, and restored (the same incarnation) it is told afresh.
    let (_g, mut hs, mut a, slot) = rig("reenter", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation));
    super::places::break_hearth(&mut hs.server.world, (cell.0, cell.1, cell.2), Some(&AuthorKey::Local(0)), false).expect("the founder breaks it");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(a.rc.remote_places().tombstone(key).map(|(i, _)| i), Some(incarnation), "gone while removed");
    super::places::place_hearth(&mut hs.server.world, cell, &AuthorKey::Local(0)).expect("restored");
    assert_eq!(hs.server.world.places.places[&key].incarnation, incarnation, "the same incarnation");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation), "shown again, with nothing else changed");
    assert_eq!(a.rc.remote_places().tombstone(key), None);

    // The map rule alone: a gone, then the same incarnation at a higher seq, then a delayed copy of the gone.
    let (srv, mut rc) = bare_client();
    send(&srv, 1, true, vec![view(key, 1, 1)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(key, 1)]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), None, "gone: a tombstone");
    send(&srv, 3, false, vec![view(key, 1, 1)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((1, 1)), "shown again");
    send(&srv, 2, false, vec![], vec![gone(key, 1)]); // the delayed copy
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((1, 1)), "a delayed copy of the gone is ignored");
}

#[test]
fn letting_go_of_every_pushed_column_tells_gone_and_re_entering_shows_the_place_again() {
    // Real interest loss: the joiner releases every column it was pushed (as `forget_far` and a drop
    // report do), the server pushes it none meanwhile, and the Place it was told of is `gone`. Entering
    // again tells it afresh: the same incarnation, a higher seq.
    let (_g, mut hs, mut a, slot) = rig("let-go-all", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation), "told of the place");
    let told_seq = hs.place_sent_for_test(slot).last_seq();

    // Nothing is pushed from here on (the server has no column to push), and the joiner lets go of all it holds.
    let columns = std::mem::take(&mut hs.server.loaded_columns);
    let mut held: Vec<(i32, i32)> = a.loaded.iter().copied().collect();
    held.extend(a.intake.part_pushed_columns(&a.loaded));
    assert!(!held.is_empty());
    for col in held {
        a.let_go(col);
    }
    run(&mut hs, &mut [&mut a], 30);
    assert!(hs.chunk_push_for_test(slot).sent_columns().next().is_none(), "the server holds no pushed column for it");
    assert_eq!(live(&a, key), None, "the place stops answering");
    let (inc, seq) = a.rc.remote_places().tombstone(key).expect("a tombstone: `gone` was sent");
    assert_eq!(inc, incarnation, "under the told incarnation");
    assert!(seq > told_seq, "a later delivery");
    assert_eq!(hs.place_sent_for_test(slot).told_len(), 0, "and the key left `told`");
    let gone_seq = hs.place_sent_for_test(slot).last_seq();
    run(&mut hs, &mut [&mut a], 60);
    assert_eq!(hs.place_sent_for_test(slot).last_seq(), gone_seq, "sent once, not on every beat");

    // Entering again: pushed afresh, the same Place is shown again with the same incarnation at a higher seq.
    hs.server.loaded_columns = columns;
    run(&mut hs, &mut [&mut a], 40);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation), "shown again, the same incarnation");
    assert_eq!(a.rc.remote_places().tombstone(key), None);
    assert!(hs.place_sent_for_test(slot).last_seq() > gone_seq, "at a higher seq");
}

#[test]
fn a_place_view_carries_a_stage_and_bits_and_nothing_that_names_anyone() {
    use super::joiner_authority::{join_guest_accept, start_open_server};
    let _g = WorldsRootGuard::new("places-state-view");
    let mut hs = start_open_server("places-state-view");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hs.server.world.pace = 2;
    let (client, slot, _) = join_guest_accept(&mut hs, "Visitor");
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    {
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.members.insert(
            AuthorKey::Npub("npub1secretmemberxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".into()),
            Member { joined_seq: 1, joined_lived_day: 0, last_name: "Secret Name".into() },
        );
        p.life_known = true;
        p.life = 900;
        p.rungs[Rung::Food.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Wood.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Stone.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Iron.index()] = RungState { progress: 700_123_456, plentiful: false };
    }
    let mut seen: Vec<(PlaceStatePacket, Vec<u8>)> = Vec::new();
    take(&mut hs, &client, &mut seen, 30);
    let (packet, _) = seen.iter().rev().find(|(p, _)| p.places.iter().any(|v| v.key() == key)).expect("the place was sent");
    let v = *packet.places.iter().find(|v| v.key() == key).unwrap();
    // Stage, aliveness, bits, the free classes, safety and the Turning rung's one step.
    let place = &hs.server.world.places.places[&key];
    assert_eq!((v.stage, v.alive, v.plentiful, v.free), (2, true, 0b0111, 0b0011), "Hamlet, alive, Food+Wood+Stone, Wood+Stone free");
    assert_eq!((v.safe, v.fed, v.turning, v.step), (true, true, Rung::Iron.index() as u8, 1));
    assert_eq!(v, crate::places_wire::view_of(place, false), "the very view the table gives");
    // Nothing that names anyone: not a name, not a key, not a progress value, in any byte.
    for (_, payload) in &seen {
        let text = String::from_utf8_lossy(payload);
        assert!(!text.contains("Secret") && !text.contains("npub1") && !text.contains("Local"), "a name or key on the wire");
        assert!(!payload.windows(4).any(|w| w == 700_123_456u32.to_le_bytes()), "a progress value on the wire");
    }

    // The step is 0 to 3 for the Turning rung, whatever its progress, never the progress itself. (Creative
    // pauses the Places system, so the progress set here stays put; a view carries the same either way.)
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    for (progress, want) in [(500_000_000u32, 0u8), (624_999_999, 0), (625_000_000, 1), (750_000_000, 2), (875_000_000, 3), (999_999_999, 3)] {
        hs.server.world.places.places.get_mut(&key).unwrap().rungs[Rung::Iron.index()] = RungState { progress, plentiful: false };
        take(&mut hs, &client, &mut seen, 220);
        let last = seen.iter().rev().flat_map(|(p, _)| p.places.iter()).find(|v| v.key() == key).copied().expect("a view");
        assert_eq!((last.turning, last.step), (Rung::Iron.index() as u8, want), "progress {progress}");
    }
    hs.server.world.places.places.get_mut(&key).unwrap().rungs[Rung::Iron.index()] = RungState { progress: 100, plentiful: false };
    take(&mut hs, &client, &mut seen, 220);
    let last = seen.iter().rev().flat_map(|(p, _)| p.places.iter()).find(|v| v.key() == key).copied().unwrap();
    assert_eq!((last.turning, last.step), (NO_TURNING, 0), "no rung Turning: step 0");
}

/// Tick the server `n` times, collecting each PlaceState packet (decoded, and its raw payload).
fn take(hs: &mut HostedServer, client: &crate::transport::ChannelClientTransport, seen: &mut Vec<(PlaceStatePacket, Vec<u8>)>, n: u32) {
    use crate::transport::ClientTransport;
    for _ in 0..n {
        hs.tick();
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push((p, payload.to_vec()));
            }
        }
    }
}

// ── Tier 3 S5: the asks on the view (protocol 105) ───────────────────

/// Run one tick at a time, at most `cap`, until `done` holds of the server.
fn run_until(hs: &mut HostedServer, j: &mut Joiner, cap: u32, what: &str, done: impl Fn(&HostedServer) -> bool) {
    for _ in 0..cap {
        if done(hs) {
            return;
        }
        run(hs, &mut [&mut *j], 1);
    }
    assert!(done(hs), "{what}: not within {cap} ticks");
}

/// Run until the Place at `key` is recounted (its `counted_tick` moves).
fn to_recount(hs: &mut HostedServer, j: &mut Joiner, key: PlaceKey) {
    let before = hs.server.world.places.places[&key].counted_tick;
    run(hs, &mut [&mut *j], 1);
    run_until(hs, j, 1_400, "a recount", |hs| hs.server.world.places.places[&key].counted_tick != before);
}

/// A quiet Place founded by the host beside a keyless joiner and told to it; then a Commons Stone placed
/// in its footprint, which closes ask 2 at the NEXT recount. Returns the rig, the key and the view the
/// joiner holds before that recount.
///
/// The seed's land here is lush enough to make the Place alive once its scan knows Life, and aliveness is
/// on the view, so once Life is known it is set low by hand (Life is not what these tests are about):
/// eased up from 0 it stays below 450 for far longer than the two recounts a test runs through. One
/// recount then shows the quiet Place's asks, and its view reaches the joiner on the next beat.
fn place_about_to_close_ask_2(tag: &str) -> (WorldsRootGuard, HostedServer, Joiner, usize, PlaceKey, PlaceView) {
    let (g, mut hs, mut a, slot) = rig(tag, false);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    run_until(&mut hs, &mut a, 3_000, "Life known", |hs| hs.server.world.places.places[&key].life_known);
    {
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.life = 0;
        p.life_rem = 0;
    }
    to_recount(&mut hs, &mut a, key);
    run(&mut hs, &mut [&mut a], 2 * crate::places_wire::BEAT_TICKS as u32);
    let place = hs.server.world.places.places[&key].clone();
    assert!(place.life_known && place.quiet(), "a quiet Place asks for Life first");
    assert!(place.asks.contains(&2), "and among those for a Commons Stone: {:?}", place.asks);
    let told = live(&a, key).expect("told of the Place").1;
    assert_eq!(told, view_of(&place, false), "the joiner holds the Place as it stands, its asks included");
    hs.server.world.place_player_block(cell.0 + 2, cell.1, cell.2, block::COMMONS_STONE);
    (g, hs, a, slot, key, told)
}

/// Run until the Place at `key` is recounted, asserting that the joiner holds `held` on every tick
/// before it: nothing else reaches it meanwhile.
fn to_recount_holding(hs: &mut HostedServer, j: &mut Joiner, key: PlaceKey, held: PlaceView) {
    let before = hs.server.world.places.places[&key].counted_tick;
    for _ in 0..1_400 {
        assert_eq!(live(j, key).map(|(_, v)| v), Some(held), "the view the joiner holds until the recount");
        run(hs, &mut [&mut *j], 1);
        if hs.server.world.places.places[&key].counted_tick != before {
            return;
        }
    }
    panic!("no recount within 1,400 ticks");
}

/// After a recount: the server's new view differs from `told` in the asks and nothing else, and it
/// reaches the joiner on the next beat (at most `BEAT_TICKS` ticks on), as one more delivery.
fn reaches_on_the_next_beat(hs: &mut HostedServer, j: &mut Joiner, slot: usize, key: PlaceKey, told: PlaceView, seq: u32) -> PlaceView {
    use crate::places_wire::BEAT_TICKS;
    let now = view_of(&hs.server.world.places.places[&key], false);
    assert_ne!((now.asks, now.closed_asks), (told.asks, told.closed_asks), "the recount moved the asks");
    assert_eq!(PlaceView { asks: told.asks, closed_asks: told.closed_asks, ..now }, told, "an ask-only change: every other field is as told");
    let mut waited = 0;
    while live(j, key).map(|(_, v)| v) != Some(now) {
        assert!(waited < BEAT_TICKS, "not on the joiner {BEAT_TICKS} ticks after the recount (the step-only hold is 200)");
        run(hs, &mut [&mut *j], 1);
        waited += 1;
    }
    assert_eq!(hs.place_sent_for_test(slot).last_seq(), seq + 1, "one delivery, the ask-only change");
    now
}

#[test]
fn an_ask_only_change_reaches_a_joiner_on_the_next_beat_and_so_does_its_expiry() {
    let (_g, mut hs, mut a, slot, key, told) = place_about_to_close_ask_2("ask-only");
    let seq = hs.place_sent_for_test(slot).last_seq();
    // The recount closes ask 2 (the Commons Stone): the tick, and ask 2 gone from the current asks.
    to_recount_holding(&mut hs, &mut a, key, told);
    let place = hs.server.world.places.places[&key].clone();
    assert_eq!(place.closed_asks & (1 << 2), 1 << 2, "ask 2 closed at the recount");
    assert!(!place.asks.contains(&2), "and is no longer asked: {:?}", place.asks);
    let ticked = reaches_on_the_next_beat(&mut hs, &mut a, slot, key, told, seq);
    assert_eq!(ticked.closed_asks & (1 << 2), 1 << 2, "the joiner holds the tick");

    // Its expiry: the tick stays on the joiner until the next recount clears it (ask 2 is no longer shown,
    // so it cannot close there), and the cleared view reaches the joiner on the next beat too.
    let seq = hs.place_sent_for_test(slot).last_seq();
    to_recount_holding(&mut hs, &mut a, key, ticked);
    assert_eq!(hs.server.world.places.places[&key].closed_asks & (1 << 2), 0, "the tick expires at the next recount");
    let expired = reaches_on_the_next_beat(&mut hs, &mut a, slot, key, ticked, seq);
    assert_eq!(expired.closed_asks & (1 << 2), 0, "and on the joiner");
}

#[test]
fn a_first_snapshot_between_recounts_carries_the_closed_asks() {
    let (_g, mut hs, mut a, _slot, key, told) = place_about_to_close_ask_2("first-ticks");
    to_recount_holding(&mut hs, &mut a, key, told);
    let at = hs.server.world.places.places[&key].counted_tick;
    assert_eq!(hs.server.world.places.places[&key].closed_asks & (1 << 2), 1 << 2, "ask 2 closed at the recount");
    // A second joiner arrives between that recount and the next.
    let mut b = Joiner::join(&mut hs, 2, false);
    settle(&mut b, &mut hs);
    run(&mut hs, &mut [&mut a, &mut b], 25);
    assert_eq!(hs.server.world.places.places[&key].counted_tick, at, "still between the two recounts");
    let (_, v) = live(&b, key).expect("the place is in B's snapshot");
    assert_eq!(hs.place_sent_for_test(b.slot).last_seq(), 1, "one delivery so far: the snapshot");
    assert_eq!(v, view_of(&hs.server.world.places.places[&key], false), "the snapshot is the Place as it stands");
    assert_eq!(v.closed_asks & (1 << 2), 1 << 2, "with the tick of the recount before it");
    assert!(!v.asks.contains(&2), "and its current asks");
}

/// The client's map rule with the asks on the view: a view delayed past the `gone` of an interest loss
/// does not bring the Place, or its ticks, back; a view of an old incarnation delayed past a refounding
/// does not replace the new Place's asks, at a lower or a higher `seq`.
#[test]
fn a_delayed_place_view_after_interest_loss_or_a_refounding_is_ignored() {
    let k = PlaceKey::new(3, -4);
    let asking = |incarnation: u32, asks: [u8; 3], closed_asks: u16| PlaceView { asks, closed_asks, ..view(k, incarnation, 1) };
    let (srv, mut rc) = bare_client();
    send(&srv, 1, true, vec![asking(1, [1, 2, 3], 0)], vec![]);
    send(&srv, 2, false, vec![asking(1, [1, 3, 0], 1 << 2)], vec![]);
    rc.poll();
    assert_eq!(rc.remote_places().view(k).map(|(_, v)| (v.asks, v.closed_asks)), Some(([1, 3, 0], 1 << 2)), "the tick reached it");
    // Interest lost: `gone` at seq 3. A copy of the seq-2 view arriving after it changes nothing.
    send(&srv, 3, false, vec![], vec![gone(k, 1)]);
    rc.poll();
    send(&srv, 2, false, vec![asking(1, [1, 3, 0], 1 << 2)], vec![]);
    rc.poll();
    assert!(rc.remote_places().view(k).is_none(), "a delayed view does not bring back a Place out of interest, nor its ticks");
    assert_eq!(rc.remote_places().tombstone(k), Some((1, 3)), "the tombstone stands");

    // Refounded: a new incarnation, its own asks and no ticks.
    let fresh = asking(2, [1, 2, 3], 0);
    send(&srv, 4, false, vec![fresh], vec![]);
    rc.poll();
    assert_eq!(rc.remote_places().view(k).map(|(i, v)| (i, *v)), Some((2, fresh)));
    // The old incarnation's ticked views, delayed: at a lower seq and at a higher one.
    send(&srv, 2, false, vec![asking(1, [1, 3, 0], 1 << 2)], vec![]);
    send(&srv, 9, false, vec![asking(1, [4, 5, 6], 1 << 1)], vec![]);
    rc.poll();
    assert_eq!(rc.remote_places().view(k).map(|(i, v)| (i, *v)), Some((2, fresh)), "the new Place's asks stand, with no tick");
    // And the new incarnation's own older view, delayed past a newer one, is ignored too.
    let closed = asking(2, [1, 3, 0], 1 << 2);
    send(&srv, 10, false, vec![closed], vec![]);
    rc.poll();
    send(&srv, 8, false, vec![fresh], vec![]);
    rc.poll();
    assert_eq!(rc.remote_places().view(k).map(|(i, v)| (i, *v)), Some((2, closed)), "a lower seq never undoes a tick");
}

/// A joiner's `ItemAction::SiteBoard`, as `GameState::send_site_board_op` sends it; the server answers
/// and the answer is accepted.
fn board_op(rig: &mut super::block_use::Rig, cell: [i32; 3], op: crate::site_board::Op) {
    use crate::joiner_actions::{Asked, Pending};
    use crate::transport::ClientTransport;
    let c = &mut rig.cs[0];
    let before = c.outcomes.len();
    let seq = c.actions.record(
        Pending { kind: Asked::SiteBoard { cell }, mob: None, hotbar_slot: 0, held: None, hand: crate::hands::Hand::Main },
        c.input_seq + 1,
    );
    let pkt = protocol::ItemActionPacket {
        seq,
        action: protocol::ItemAction::SiteBoard { pos: cell, op },
        events_applied: c.events,
        hand: crate::hands::Hand::Main,
    };
    c.transport.send_to_server(&protocol::serialize_packet(PacketType::ItemAction, &pkt));
    rig.ticks(3);
    assert_eq!(rig.cs[0].outcomes.len(), before + 1, "answered once");
    assert!(rig.cs[0].last().accepted, "accepted: {:?}", rig.cs[0].last());
}

/// The asks ride the Place view; a board's player jobs still ride the board's block view, untouched by
/// them: the joiner is shown exactly the jobs, an op's index names a job, and the board's own list holds
/// no ask. On a dedicated server and on a lending host.
#[test]
fn ordinary_board_jobs_still_reach_a_joiner_as_the_block_view() {
    use super::block_use::Rig;
    use crate::places::state::Place;
    use crate::protocol::BlockView;
    use crate::site_board::{Job, Op, Task};
    for lent in [false, true] {
        let _g = WorldsRootGuard::new(if lent { "asks-board-lent" } else { "asks-board" });
        let mut rig = if lent { Rig::lent("asks-board", 1) } else { Rig::dedicated("asks-board", 1) };
        let cell = rig.place(2, block::SITE_BOARD);
        // The board stands in a Place showing three asks and two ticks. The world has no pace, so no
        // recount moves them: the jobs' path is what is under test.
        rig.world().pace = 0;
        let key = PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16));
        let mut place = Place::new(key, PlaceKind::Village, 1);
        place.asks = [1, 3, 7];
        place.closed_asks = (1 << 2) | (1 << 5);
        rig.world().places.places.insert(key, place);

        board_op(&mut rig, cell, Op::add(Job::DigWell));
        board_op(&mut rig, cell, Op::add(Job::BuildRoof));
        board_op(&mut rig, cell, Op::toggle(0, Job::DigWell));
        let want = vec![Task { job: Job::DigWell, done: true }, Task { job: Job::BuildRoof, done: false }];
        let at = (cell[0], cell[1], cell[2]);
        assert_eq!(rig.world().site_boards[&at].tasks, want, "lent {lent}: the board's own list is the jobs, index 0 the first job");
        assert_eq!(
            rig.cs[0].view_at(cell),
            Some(&BlockView::SiteBoard { tasks: vec![(Job::DigWell.to_u8(), true), (Job::BuildRoof.to_u8(), false)] }),
            "lent {lent}: the joiner is shown the jobs, and only the jobs, as the block view"
        );
        assert_eq!(rig.cs[0].world.site_boards.get(&at).map(|b| &b.tasks), Some(&want), "lent {lent}: in its own world");
        let v = view_of(&rig.world().places.places[&key], false);
        assert_eq!((v.asks, v.closed_asks), ([1, 3, 7], (1 << 2) | (1 << 5)), "lent {lent}: the asks ride the Place view, untouched by the jobs");
    }
}

// ── The client's map rule, fed by hand ───────────────────────────────

fn bare_client() -> (ChannelServerTransport, RemoteClient) {
    let (srv, client) = channel_pair();
    let rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
    (srv, rc)
}

fn view(key: PlaceKey, incarnation: u32, stage: u8) -> PlaceView {
    PlaceView {
        cx: key.cx,
        cz: key.cz,
        incarnation,
        hearth_y: 70,
        stage,
        village: false,
        alive: true,
        plentiful: 0,
        free: 0,
        safe: false,
        fed: false,
        turning: NO_TURNING,
        step: 0,
        you_are_member: false,
        asks: [0; 3],
        closed_asks: 0,
        works: [None; 4],
    }
}

fn gone(key: PlaceKey, incarnation: u32) -> PlaceGone {
    PlaceGone { cx: key.cx, cz: key.cz, incarnation }
}

fn send(srv: &ChannelServerTransport, seq: u32, full: bool, places: Vec<PlaceView>, gone: Vec<PlaceGone>) {
    let packet = PlaceStatePacket { seq, full, places, gone };
    srv.send_to_client(&protocol::serialize_packet(PacketType::PlaceState, &packet));
}

/// The live view's (incarnation, stage), if there is one.
fn stage_of(rc: &RemoteClient, key: PlaceKey) -> Option<(u32, u8)> {
    rc.remote_places().view(key).map(|(inc, v)| (inc, v.stage))
}

#[test]
fn a_delayed_place_state_never_undoes_a_newer_one() {
    let k = PlaceKey::new(0, 0);
    let l = PlaceKey::new(20, 20);
    let (srv, mut rc) = bare_client();
    // A change (seq 2) arrives before the initial full snapshot (seq 1): held, then landed after it.
    send(&srv, 2, false, vec![view(k, 1, 2)], vec![]);
    rc.poll();
    assert!(rc.remote_places().is_waiting(), "waiting for the snapshot");
    assert_eq!((rc.remote_places().held_len(), stage_of(&rc, k)), (1, None), "held, applied to nothing");
    send(&srv, 1, true, vec![view(k, 1, 1), view(l, 1, 1)], vec![]);
    rc.poll();
    assert!(!rc.remote_places().is_waiting());
    assert_eq!(stage_of(&rc, k), Some((1, 2)), "the held change landed after the snapshot");
    assert_eq!(stage_of(&rc, l), Some((1, 1)));
    // Later changes, then a duplicate of the full snapshot: ignored whole, and nothing is dropped.
    send(&srv, 3, false, vec![view(l, 1, 3)], vec![]);
    rc.poll();
    send(&srv, 1, true, vec![view(k, 1, 1)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, k), Some((1, 2)), "the duplicate snapshot undoes nothing");
    assert_eq!(stage_of(&rc, l), Some((1, 3)), "and drops nothing");
    assert_eq!(rc.remote_places().floor(), 1);
    // A delayed older change for a key is ignored too.
    send(&srv, 2, false, vec![view(l, 1, 9)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(k, 1)]);
    rc.poll();
    assert_eq!((stage_of(&rc, l), stage_of(&rc, k)), (Some((1, 3)), Some((1, 2))));
}

// ── The keyless client rule ──────────────────────────────────────────

#[test]
fn a_joiner_with_no_key_founds_no_place_but_sets_a_village_hearth() {
    use crate::places::hearth::TOAST_SIGN_IN;
    use crate::places::state::Place;
    use crate::places_client::hearth_placement_refusal as refusal;
    let (_g, mut hs, mut j, slot) = rig("keyless-rule", false);
    assert!(j.rc.is_keyless(), "its JoinRequest carried no auth_event");
    assert_eq!(TOAST_SIGN_IN, "Sign in to found a place.");
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let (x, z) = (cell.0, cell.2);
    run(&mut hs, &mut [&mut j], 30);
    // Outside every live Place it was told of: its client places nothing, takes nothing, shows the line.
    assert_eq!(refusal(j.rc.is_keyless(), hs.server.world.pace, j.rc.remote_places(), x, z), Some(TOAST_SIGN_IN));
    // A founding sent anyway is refused by the authority and undone.
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "refused and undone");
    assert!(hs.server.world.places.places.is_empty(), "no Place");
    // A signed-in client of the same world is not held by it.
    assert_eq!(refusal(false, hs.server.world.pace, j.rc.remote_places(), x, z), None);
    // A world with no pace: a Hearth is an ordinary block, keyless or not.
    assert_eq!(refusal(true, 0, j.rc.remote_places(), x, z), None);

    // Inside a village Place it was told of: it places as anyone does, and its Hearth is the village's.
    let key = key_of(cell);
    hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
    run(&mut hs, &mut [&mut j], 30);
    assert!(live(&j, key).is_some(), "told of the village");
    assert_eq!(refusal(j.rc.is_keyless(), hs.server.world.pace, j.rc.remote_places(), x, z), None, "inside a live village with no hearth");
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    let p = &hs.server.world.places.places[&key];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Village, Some(cell)), "the village's hearth");
    assert!(p.founder.is_none() && p.members.is_empty(), "no standing given");
    // Its hearth is set now. The footprint is the whole 9 x 9: a column four away is still inside the village
    // (it has a hearth), five away is outside it but the new 9 x 9 would overlap it, nine away is open land.
    run(&mut hs, &mut [&mut j], 30);
    let p = |dx: i32| refusal(true, 2, j.rc.remote_places(), x + dx * 16, z);
    assert_eq!(p(4), Some(crate::places::hearth::TOAST_HAS_HEARTH));
    assert_eq!(p(5), Some(crate::places::hearth::TOAST_VILLAGE));
    assert_eq!(p(9), Some(TOAST_SIGN_IN));
}

// ── The client's prediction of the placement order (T §3.1), Mirror ──────────

/// A Mirror joiner's Hearth placement as the game loop makes it: the client's prediction first
/// (`hearth_placement_refusal`, from the Places it was told of), and only when it lets the placement
/// through the item is taken from a REAL inventory and the edit sent. Returns the refusal line the
/// client showed, if any.
fn mirror_hearth(
    j: &mut Joiner,
    hs: &mut HostedServer,
    inv: &mut crate::inventory::Inventory,
    cell: (i32, i32, i32),
) -> Option<&'static str> {
    if let Some(why) = crate::places_client::hearth_placement_refusal(j.rc.is_keyless(), hs.server.world.pace, j.rc.remote_places(), cell.0, cell.2) {
        return Some(why);
    }
    assert_eq!(inv.take_placeable_from_hotbar(0), Some(block::HEARTH), "the item is taken from the real inventory");
    wire(j, hs, edit(cell, block::HEARTH));
    None
}

fn hearths_held(inv: &crate::inventory::Inventory) -> u32 {
    inv.slots_iter().flatten().filter(|s| s.item == crate::item::Item::Block(block::HEARTH)).map(|s| u32::from(s.count)).sum()
}

fn hearth_inventory() -> crate::inventory::Inventory {
    let mut inv = crate::inventory::Inventory::new();
    inv.auto_refill = false;
    inv.set_slot(0, Some(crate::item::ItemStack::new_block(block::HEARTH, 2)));
    inv
}

/// Put a Place (kind, incarnation, hearth) at `key` in the server's table, its Hearth block standing.
fn put_place(hs: &mut HostedServer, key: PlaceKey, kind: PlaceKind, incarnation: u32, hearth: Option<(i32, i32, i32)>) {
    use crate::places::state::Place;
    let mut p = Place::new(key, kind, incarnation);
    p.hearth = hearth;
    if let Some(c) = hearth {
        hs.server.world.set_block(c.0, c.1, c.2, block::HEARTH);
    }
    hs.server.world.places.places.insert(key, p);
}

/// The Mirror half of T §3.1's client prediction, for a keyed or a keyless joiner: a Hearth placed
/// inside a Hearth-founded Place, inside a village that has a hearth, or overlapping a known Place
/// takes nothing from the real inventory and leaves no block; a village with no hearth takes one.
fn mirror_refusals_take_nothing(signed: bool) {
    use crate::places::hearth::{TOAST_CLAIMED, TOAST_HAS_HEARTH};
    let (_g, mut hs, mut j, slot) = rig(if signed { "predict-keyed" } else { "predict-keyless" }, signed);
    let mut inv = hearth_inventory();
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = key_of(cell);
    let nothing_placed = |hs: &HostedServer, j: &Joiner, c: (i32, i32, i32)| {
        assert_eq!(hs.server.world.get_block(c.0, c.1, c.2), block::AIR, "no block on the server");
        assert_eq!(j.world.get_block(c.0, c.1, c.2), block::AIR, "none predicted on the client");
    };
    // A cell beside the Hearth's own, in reach and inside its Place, and one far to the east that no
    // Place holds: both made air on the server and on the client, so "no block" means no block.
    let beside = (cell.0 + 1, cell.1, cell.2);
    let target = ((key.cx + 3) * 16 + 8, cell.1, key.cz * 16 + 8);
    for c in [beside, target] {
        hs.server.world.set_block(c.0, c.1, c.2, block::AIR);
        j.world.set_block(c.0, c.1, c.2, block::AIR);
    }

    // Inside another's Hearth-founded Place.
    founded_by_the_host(&mut hs, cell);
    run(&mut hs, &mut [&mut j], 30);
    assert!(live(&j, key).is_some(), "told of the place");
    // Without the prediction the authority refuses this edit: the item would be lost in Mirror.
    assert!(hs.validate_block_edit(slot, &edit(beside, block::HEARTH), protocol::ItemRef::Empty.to_wire(), 0).is_err());
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, beside), Some(TOAST_CLAIMED));
    assert_eq!(hearths_held(&inv), 2, "nothing taken");
    nothing_placed(&hs, &j, beside);
    assert_eq!(hs.server.world.places.places.len(), 1, "and no Place");

    // Inside a village that has a hearth.
    hs.server.world.places.places.remove(&key);
    put_place(&mut hs, key, PlaceKind::Village, 2, Some(cell));
    run(&mut hs, &mut [&mut j], 30);
    assert_eq!(live(&j, key).map(|(i, v)| (i, v.village)), Some((2, true)), "told of the village");
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, beside), Some(TOAST_HAS_HEARTH));
    assert_eq!(hearths_held(&inv), 2, "nothing taken");
    nothing_placed(&hs, &j, beside);

    // Overlapping a known Place without standing inside it: a Place five columns west, the target
    // three columns east (eight apart, so the two 9 x 9 footprints meet; the target is outside its own).
    hs.server.world.places.places.remove(&key);
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
    let west = PlaceKey::new(key.cx - 5, key.cz);
    put_place(&mut hs, west, PlaceKind::Hearth, 3, Some(((key.cx - 5) * 16 + 8, cell.1, key.cz * 16 + 8)));
    run(&mut hs, &mut [&mut j], 30);
    assert_eq!(live(&j, west).map(|(i, _)| i), Some(3), "told of it");
    assert!(j.rc.remote_places().live_at_column(key.cx + 3, key.cz).is_none(), "the target column is open");
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, target), Some(TOAST_CLAIMED));
    assert_eq!(hearths_held(&inv), 2, "nothing taken");
    nothing_placed(&hs, &j, target);

    // A village with no hearth: it places, keyed or keyless, and the item is taken.
    hs.server.world.places.places.remove(&west);
    hs.server.world.set_block((key.cx - 5) * 16 + 8, cell.1, key.cz * 16 + 8, block::AIR);
    put_place(&mut hs, key, PlaceKind::Village, 4, None);
    run(&mut hs, &mut [&mut j], 30);
    assert_eq!(live(&j, key).map(|(i, v)| (i, v.village, v.hearth_y)), Some((4, true, i16::MIN)));
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, cell), None);
    assert_eq!(hearths_held(&inv), 1, "one taken");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH, "the village's hearth");
    assert_eq!(hs.server.world.places.places[&key].hearth, Some(cell));
}

#[test]
fn a_mirror_keyless_joiner_loses_no_hearth_to_a_refusal_its_client_could_predict() {
    mirror_refusals_take_nothing(false);
}

#[test]
fn a_mirror_keyed_joiner_loses_no_hearth_to_a_refusal_its_client_could_predict() {
    mirror_refusals_take_nothing(true);
}

#[test]
fn a_mirror_keyed_joiner_on_open_land_founds_and_a_keyless_one_is_told_to_sign_in() {
    use crate::places::hearth::TOAST_SIGN_IN;
    // Keyed: the client lets it through, an item is taken, the authority founds the Place for it.
    let (_g, mut hs, mut j, slot) = rig("predict-open-keyed", true);
    let mut inv = hearth_inventory();
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    run(&mut hs, &mut [&mut j], 30);
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, cell), None, "open land, keyed: placed");
    assert_eq!(hearths_held(&inv), 1, "one taken");
    let p = &hs.server.world.places.places[&key_of(cell)];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Hearth, Some(cell)));
    assert!(p.founder.is_some(), "founded for its key");
    drop(j);
    drop(hs);
    drop(_g);

    // Keyless: nothing taken, nothing sent.
    let (_g, mut hs, mut j, slot) = rig("predict-open-keyless", false);
    let mut inv = hearth_inventory();
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    run(&mut hs, &mut [&mut j], 30);
    assert_eq!(mirror_hearth(&mut j, &mut hs, &mut inv, cell), Some(TOAST_SIGN_IN));
    assert_eq!(hearths_held(&inv), 2, "nothing taken");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR);
    assert!(hs.server.world.places.places.is_empty());
}

// ── The lend window ──────────────────────────────────────────────────

#[test]
fn a_lent_worlds_place_state_reaches_its_joiner() {
    use super::lent_world::{join_guest_lent, start_lent};
    use crate::transport::ClientTransport;
    let _g = WorldsRootGuard::new("places-state-lent");
    let (mut hs, mut host) = start_lent("places-state");
    host.world.pace = 2;
    let (client, slot) = join_guest_lent(&mut hs, &mut host, "Visitor");
    // The place is the host's: its table is the lent world's, founded as the host's seat does.
    let cell = {
        let at = hs.server.players[slot].player.pos;
        (at.x.floor() as i32 + 2, at.y.floor() as i32, at.z.floor() as i32)
    };
    super::places::place_hearth(&mut host.world, cell, &AuthorKey::Local(0)).expect("the host's Hearth");
    let key = key_of(cell);
    let incarnation = host.world.places.places[&key].incarnation;
    let mut seen: Vec<PlaceStatePacket> = Vec::new();
    for _ in 0..40 {
        host.lend_tick(&mut hs);
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push(p);
            }
        }
    }
    let told = seen.iter().flat_map(|p| p.places.iter()).find(|v| v.key() == key).expect("the lent world's place reached its joiner");
    assert_eq!((told.incarnation, told.hearth_y), (incarnation, cell.1 as i16));
    assert!(seen.windows(2).all(|w| w[1].seq == w[0].seq + 1), "consecutive seqs on one connection");
    // Forgotten on the host's table: `gone`, under the told incarnation.
    host.world.places.places.remove(&key);
    seen.clear();
    for _ in 0..40 {
        host.lend_tick(&mut hs);
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push(p);
            }
        }
    }
    let gones: Vec<_> = seen.iter().flat_map(|p| p.gone.iter().copied()).collect();
    assert_eq!(gones, vec![gone(key, incarnation)], "one gone, once");
}

// ── Tier 3 S2 B5b: the player's own sign for a joined seat (T §7.4) ──────────────────────────

/// A real signed joiner through the real server and `RemoteClient`: no sign on the first snapshot, one
/// sign when a Place it already knew names it a member (the authority's `you_are_member` bit, carried
/// as a change), none again; a joiner that comes in already a member, and a fresh connection, get none
/// (the first look at a Place never toasts); the sign names the Hearth's height for the lighting.
#[test]
fn a_joined_seat_gets_its_sign_only_when_a_known_place_names_it_a_member() {
    use super::places_joined::{npub, SECRET};
    let (_g, mut hs, mut a, slot_a) = rig("own-sign", true);
    let cell = cell_beside(&hs, slot_a, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    run(&mut hs, &mut [&mut a], 30);
    let (_, v) = live(&a, key).expect("the Place reached A");
    assert!(!v.you_are_member);
    assert!(a.rc.standing_sign_looks().is_empty(), "the first look at the first snapshot: no sign");
    assert!(a.rc.standing_sign_looks().is_empty(), "and none while nothing changes");

    // The day mark would do this; the table is what the authority's next Places step sends.
    let member = || Member { joined_seq: 5, joined_lived_day: 1, last_name: "Visitor".into() };
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(AuthorKey::Npub(npub()), member());
    run(&mut hs, &mut [&mut a], 30);
    assert!(live(&a, key).expect("still told of").1.you_are_member, "the authority said so");
    assert_eq!(a.rc.standing_sign_looks(), vec![(key, cell.1 as i16)], "one sign, with the Hearth's height");
    assert!(a.rc.standing_sign_looks().is_empty(), "no second sign");
    run(&mut hs, &mut [&mut a], 30);
    assert!(a.rc.standing_sign_looks().is_empty(), "nor later");

    // A joiner who comes in already a member of a Place it has never looked at: a first look.
    let other: [u8; 32] = [0x38; 32];
    let other_npub = crate::hosted_server::pubkey_to_npub(&nostr::Keys::new(nostr::SecretKey::from_slice(&other).unwrap()).public_key().to_bytes());
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(AuthorKey::Npub(other_npub), member());
    let mut b = Joiner::join_signed(&mut hs, 2, other);
    settle(&mut b, &mut hs);
    run(&mut hs, &mut [&mut a, &mut b], 30);
    assert!(live(&b, key).expect("B was told").1.you_are_member, "B is of the Place from the start");
    assert!(b.rc.standing_sign_looks().is_empty(), "a member at its first look: no sign (a reconnect is the same)");
    assert!(b.rc.standing_sign_looks().is_empty());
}
