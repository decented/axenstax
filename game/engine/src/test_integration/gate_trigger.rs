//! Tier 3 S12a step J3a — the arch's layout as one unit and the Gate's trigger (D11, R-J1a-1).
//!
//! The trigger lives in `cart::tick_carts`, whichever side runs `SimSystem::Carts`. The seam tests roll real
//! carts with the real `tick_carts` over a plain local world (what a standalone client runs); the routing
//! tests drive a real lending `HostedServer` (`lent_world`), where the server rolls the host's carts and its
//! joiners': the host seat's ride reaches its client through the outbox (`SimEvent::GateEntered`), and a
//! joiner hears of its own ride (packet 84) only while the line there names it (D3, D5).
//!
//! The rig is J2's `build_arch`: buffer at `BUFFER`, a 16-cell run-up along -z (run-up cell `k` is
//! `BUFFER - (0, 0, k)`), the lamp beside cell 16. Towards the arch is +z.

use glam::Vec3;

use super::gate_join::{build_arch, contact, join, known, push, set_line, start_lent, OTHER, RIDER};
use crate::block;
use crate::cart::{self, GateEntry};
use crate::comms::Tier;
use crate::gates::{self, Cell};
use crate::protocol::{self, PacketType};
use crate::save::WorldsRootGuard;
use crate::sim_mobs::SimEvent;
use crate::transport::{ChannelClientTransport, ClientTransport as _};
use crate::world::World;

const BUFFER: Cell = (0, 70, 0);
const NAMED: [u8; 32] = [0xA1; 32];
/// Enough ticks for a cart to roll the whole rig (17 cells at `CART_SPEED`) and park.
const RIDE_TICKS: u32 = 400;
const TOWARDS_THE_ARCH: Vec3 = Vec3::Z;
const AWAY: Vec3 = Vec3::NEG_Z;

/// Run-up cell `k` of a rig whose buffer is `buffer` (1 is next to the buffer, 16 beside the lamp).
fn up(buffer: Cell, k: i32) -> Cell {
    (buffer.0, buffer.1, buffer.2 - k)
}

fn run_up(k: i32) -> Cell {
    up(BUFFER, k)
}

/// A plain local world with the rig and a line on it: its keystone, the working arch.
fn rig() -> (World, hecs::World, Cell) {
    let mut w = World::new();
    let keystone = build_arch(&mut w, BUFFER);
    gates::set_line(&mut w, keystone, NAMED).unwrap();
    assert_eq!(gates::working_arch(&w).map(|(c, _)| c), Some(keystone), "the rig's arch works");
    (w, hecs::World::new(), keystone)
}

/// A cart on `at`, ridden or not (`Ridden`, as a seat carries), and dispatched looking `look`.
fn cart_at(w: &mut World, ecs: &mut hecs::World, at: Cell, ridden: bool, look: Vec3) -> hecs::Entity {
    let id = cart::spawn_cart(ecs, at);
    assert_eq!(cart::dispatch_cart(ecs, w, at, look), Some(id), "the cart sets off");
    if ridden {
        ecs.insert_one(id, crate::entity::Ridden).unwrap();
    }
    id
}

fn data(ecs: &hecs::World, id: hecs::Entity) -> cart::CartData {
    (*ecs.get::<&cart::CartData>(id).unwrap()).clone()
}

/// Roll every cart with the real `tick_carts` until all have parked (or `max` ticks): what it reported.
fn roll(w: &mut World, ecs: &mut hecs::World, max: u32) -> Vec<GateEntry> {
    let mut out = Vec::new();
    for _ in 0..max {
        out.extend(cart::tick_carts(ecs, w));
        if ecs.query::<&cart::CartData>().iter().all(|(_, c)| c.speed <= 0.0) {
            break;
        }
    }
    out
}

/// Dispatch the parked cart `id` from where it stands, looking `look`, and roll it until it parks.
fn send(w: &mut World, ecs: &mut hecs::World, id: hecs::Entity, look: Vec3) -> Vec<GateEntry> {
    let at = data(ecs, id).cell;
    // Its own rider (if any) sends it.
    assert_eq!(cart::dispatch_cart_as(ecs, w, at, look, Some(id)), Some(id));
    roll(w, ecs, RIDE_TICKS)
}

// ── The seam (a plain local world's client runs these carts) ─────────

/// Rail polish — a parked cart someone sits in (an arrival cart at the lamp with its rider still aboard) is
/// never sent from under them by another seat's Use: its motion and its cargo stay as they are, and the depot's
/// freight stays in the depot. Its own rider may send it.
#[test]
fn a_ridden_cart_is_not_dispatched_by_another_seat() {
    let (mut w, mut ecs, _keystone) = rig();
    let at = run_up(16);
    let depot = (at.0 - 1, at.1, at.2);
    w.set_block(depot.0, depot.1, depot.2, block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(crate::item::ItemStack::new_block(block::STONE, 5));
    w.insert_chest(depot, chest);
    let id = cart::spawn_cart(&mut ecs, at);
    let mut ride = crate::riding::RideState::default();
    crate::riding::mount(&mut ecs, id, &mut ride);
    let before = data(&ecs, id);
    assert_eq!(cart::dispatch_cart(&mut ecs, &mut w, at, TOWARDS_THE_ARCH), None, "another seat cannot send it");
    assert_eq!(cart::dispatch_cart_as(&mut ecs, &mut w, at, TOWARDS_THE_ARCH, None), None);
    let after = data(&ecs, id);
    assert_eq!((after.speed, after.came_from), (before.speed, before.came_from), "its motion untouched");
    assert!(after.cargo.slots.iter().all(Option::is_none), "no freight loaded");
    assert!(w.chest_at(depot).unwrap().slots[0].is_some(), "the depot keeps its freight");
    assert_eq!(cart::dispatch_cart_as(&mut ecs, &mut w, at, TOWARDS_THE_ARCH, Some(id)), Some(id), "its rider sends it");
}

/// D11 — a ridden cart that rolls the whole run-up into the buffer is reported once, naming the working arch,
/// before it parks; it parks on the buffer, its count cleared. Lying there, or rolled out again (away from
/// the arch), it reports nothing; brought back, it is a second arrival and reports once more.
#[test]
fn the_trigger_fires_once_per_arrival() {
    let (mut w, mut ecs, keystone) = rig();
    let id = cart_at(&mut w, &mut ecs, run_up(16), true, TOWARDS_THE_ARCH);
    let mut first = Vec::new();
    let mut entered_at = None;
    for t in 0..RIDE_TICKS {
        let got = cart::tick_carts(&mut ecs, &mut w);
        if !got.is_empty() && entered_at.is_none() {
            entered_at = Some((t, data(&ecs, id)));
        }
        first.extend(got);
    }
    assert_eq!(first, vec![GateEntry { cart: id, keystone }], "one entry, naming the arch");
    let (_, at_entry) = entered_at.unwrap();
    assert_eq!(at_entry.cell, BUFFER, "reported as it entered the buffer");
    assert!(at_entry.speed > 0.0, "before the park (the rider is still seated)");
    let parked = data(&ecs, id);
    assert_eq!((parked.cell, parked.speed, parked.run_up), (BUFFER, 0.0, 0), "parked on the buffer, the count cleared");
    assert!(roll(&mut w, &mut ecs, 100).is_empty(), "a parked cart says nothing more");

    assert!(send(&mut w, &mut ecs, id, AWAY).is_empty(), "rolling out, away from the arch");
    assert_eq!(data(&ecs, id).cell, run_up(16), "back at the run-up's start");
    assert_eq!(send(&mut w, &mut ecs, id, TOWARDS_THE_ARCH), vec![GateEntry { cart: id, keystone }], "a second arrival");
}

/// D11 — only an occupied cart triggers: an empty one rolls the whole run-up into the buffer and parks, and
/// nothing is reported. The same cart ridden does (the positive control).
#[test]
fn an_empty_cart_does_nothing() {
    let (mut w, mut ecs, keystone) = rig();
    let id = cart_at(&mut w, &mut ecs, run_up(16), false, TOWARDS_THE_ARCH);
    assert!(roll(&mut w, &mut ecs, RIDE_TICKS).is_empty(), "an empty cart is no ride");
    assert_eq!(data(&ecs, id).cell, BUFFER, "though it rolled the run-up and parked under the arch");
    assert!(send(&mut w, &mut ecs, id, AWAY).is_empty());
    ecs.insert_one(id, crate::entity::Ridden).unwrap();
    assert_eq!(send(&mut w, &mut ecs, id, TOWARDS_THE_ARCH), vec![GateEntry { cart: id, keystone }], "ridden, it is");
}

/// D11 [R2-N2] — the run-up must be rolled: a ridden cart set off from inside it (cell 15, 8 or 1) enters the
/// buffer moving towards the arch and parks, and nothing is reported. A stop part-way starts the count again.
/// The controls: from the lamp's cell (16), and from further back along a longer track (the cells beyond the
/// run-up do not count, the 16 do), it fires.
#[test]
fn a_cart_started_inside_the_run_up_does_nothing() {
    for start in [15, 8, 1] {
        let (mut w, mut ecs, _) = rig();
        let id = cart_at(&mut w, &mut ecs, run_up(start), true, TOWARDS_THE_ARCH);
        assert!(roll(&mut w, &mut ecs, RIDE_TICKS).is_empty(), "set off from run-up cell {start}");
        assert_eq!(data(&ecs, id).cell, BUFFER, "it still parked under the arch (from {start})");
    }
    // A stop part-way: the count starts again, so the rest of the run-up is not enough.
    let (mut w, mut ecs, keystone) = rig();
    let id = cart_at(&mut w, &mut ecs, run_up(16), true, TOWARDS_THE_ARCH);
    for _ in 0..200 {
        assert!(cart::tick_carts(&mut ecs, &mut w).is_empty());
        if data(&ecs, id).cell == run_up(4) {
            break;
        }
    }
    assert_eq!(data(&ecs, id).cell, run_up(4));
    assert!(data(&ecs, id).run_up >= 12, "it had counted the cells it rolled");
    ecs.get::<&mut cart::CartData>(id).unwrap().speed = 0.0;
    assert!(cart::tick_carts(&mut ecs, &mut w).is_empty());
    assert_eq!(data(&ecs, id).run_up, 0, "a stop starts the count again");
    assert!(send(&mut w, &mut ecs, id, TOWARDS_THE_ARCH).is_empty(), "the last four cells are not a run-up");
    // From the lamp's cell: it fires.
    assert!(send(&mut w, &mut ecs, id, AWAY).is_empty());
    assert_eq!(send(&mut w, &mut ecs, id, TOWARDS_THE_ARCH), vec![GateEntry { cart: id, keystone }]);
    // From further back, along a longer straight track: it fires once.
    let (mut w, mut ecs, keystone) = rig();
    for k in 17..=24 {
        let (x, y, z) = run_up(k);
        w.set_block(x, y, z, crate::rail::TRACK);
    }
    assert!(gates::layout_valid(&w, keystone), "a longer straight track with the lamp at cell 16 is valid");
    let id = cart_at(&mut w, &mut ecs, run_up(24), true, TOWARDS_THE_ARCH);
    let (mut entries, mut beyond) = (Vec::new(), 0);
    for _ in 0..2 * RIDE_TICKS {
        entries.extend(cart::tick_carts(&mut ecs, &mut w));
        let c = data(&ecs, id);
        if c.cell.2 <= run_up(16).2 && c.speed > 0.0 {
            // J3a-10 — a hop that leaves a cell beyond the run-up counts nothing, even moving in.
            beyond += 1;
            assert_eq!(c.run_up, 0, "the cells beyond the run-up do not count (at {:?})", c.cell);
        }
        if c.speed <= 0.0 {
            break;
        }
    }
    assert!(beyond > 0, "the cart rolled the cells beyond the run-up");
    assert_eq!(entries, vec![GateEntry { cart: id, keystone }]);
}

/// Rebuild the rig's run-up as `cells` (in order away from the buffer), the lamp beside the last of them, on
/// `across` (+x or -x of it).
fn relay(w: &mut World, cells: &[Cell], lamp: Cell) {
    for k in 1..=16 {
        let (x, y, z) = run_up(k);
        w.set_block(x, y, z, block::AIR);
    }
    let (x, y, z) = (BUFFER.0 + 1, BUFFER.1, BUFFER.2 - 16);
    w.set_block(x, y, z, block::AIR);
    for &(x, y, z) in cells {
        w.set_block(x, y, z, crate::rail::TRACK);
    }
    w.set_block(lamp.0, lamp.1, lamp.2, block::SIGNAL_LAMP);
}

/// D11 — the run-up must be at least 16 straight level cells: one of 15 (the lamp beside its last), 20
/// straight cells with the lamp beside the 15th, a run-up bent half-way, and one that climbs a ramp are not
/// valid layouts. The arch has no working line (its lamp is dark) and a ridden cart rolled from the far end
/// into the buffer reports nothing.
#[test]
fn a_short_or_bent_run_up_does_nothing() {
    let (bx, by, bz) = BUFFER;
    let straight = |n: i32| (1..=n).map(run_up).collect::<Vec<_>>();
    let mut bent: Vec<Cell> = (1..=8).map(run_up).collect();
    bent.extend((1..=8).map(|dx| (bx + dx, by, bz - 8)));
    let mut sloped: Vec<Cell> = (1..=8).map(run_up).collect();
    sloped.extend((9..=16).map(|k| (bx, by + 1, bz - k)));
    let cases: [(&str, Vec<Cell>, Cell, Cell); 4] = [
        ("15 cells", straight(15), (bx + 1, by, bz - 15), run_up(15)),
        ("lamp at 15 of 20", straight(20), (bx + 1, by, bz - 15), run_up(20)),
        ("bent", bent, (bx + 8, by, bz - 9), (bx + 8, by, bz - 8)),
        ("sloped", sloped, (bx + 1, by + 1, bz - 16), (bx, by + 1, bz - 16)),
    ];
    for (name, cells, lamp, start) in cases {
        let (mut w, mut ecs, keystone) = rig();
        relay(&mut w, &cells, lamp);
        assert_eq!(gates::layout_of(&w, keystone), None, "{name}: not a valid layout");
        assert_eq!(gates::working_arch(&w), None, "{name}: no working line, the lamp is dark");
        assert_eq!(w.gates.line_at(keystone).map(|l| l.destination), Some(NAMED), "{name}: the line is kept");
        let look = if name == "bent" { Vec3::NEG_X } else { TOWARDS_THE_ARCH };
        let id = cart_at(&mut w, &mut ecs, start, true, look);
        assert!(roll(&mut w, &mut ecs, 2 * RIDE_TICKS).is_empty(), "{name}: nothing happens");
        assert_eq!(data(&ecs, id).cell, BUFFER, "{name}: the cart still rolled into the buffer");
    }
}

/// D11 — the buffer must be a terminus under the arch: with the track running on through the arch the cart
/// does not park there and nothing triggers (and the arch has no working line). The far side is a whole
/// run-up of its own (16 straight cells, a lamp beside the 16th), so only the terminus rule refuses it.
#[test]
fn a_through_track_does_not_park_or_trigger() {
    let (mut w, mut ecs, keystone) = rig();
    let (bx, by, bz) = BUFFER;
    for dz in 1..=16 {
        w.set_block(bx, by, bz + dz, crate::rail::TRACK);
    }
    w.set_block(bx + 1, by, bz + 16, block::SIGNAL_LAMP);
    assert_eq!(gates::layout_of(&w, keystone), None, "a through track is not a terminus");
    assert_eq!(gates::working_arch(&w), None);
    let id = cart_at(&mut w, &mut ecs, run_up(16), true, TOWARDS_THE_ARCH);
    assert!(roll(&mut w, &mut ecs, 2 * RIDE_TICKS).is_empty(), "nothing triggers");
    assert_eq!(data(&ecs, id).cell, (bx, by, bz + 16), "the cart rolled on through the arch, to the end of the track");
}

/// D11, R-J1a-1 — the layout is checked as one unit: the rig is valid (with the lamp either side of cell 16),
/// and each part taken away or changed makes it not valid: a post cell, a top-row end, a post that is a
/// slab, a cell under the keystone filled, the lamp, the buffer's track, a branch off the run-up, the
/// keystone itself.
#[test]
fn the_layout_is_checked_as_one_unit() {
    let (bx, by, bz) = BUFFER;
    let (w, _, keystone) = rig();
    assert_eq!(
        gates::layout_of(&w, keystone),
        Some(gates::Layout { keystone, buffer: BUFFER, out: (0, -1), cells: 16 }),
        "the rig is valid: 16 run-up cells along -z"
    );
    let other_side = |w: &mut World| {
        w.set_block(bx + 1, by, bz - 16, block::AIR);
        w.set_block(bx - 1, by, bz - 16, block::SIGNAL_LAMP);
    };
    let (mut w, _, keystone) = rig();
    other_side(&mut w);
    assert!(gates::layout_valid(&w, keystone), "the lamp may stand either side of the first cell");
    type Break = fn(&mut World);
    let breaks: [(&str, Break); 10] = [
        ("a post's foot", |w| w.set_block(BUFFER.0 - 1, BUFFER.1, BUFFER.2, block::AIR)),
        ("a post's middle", |w| w.set_block(BUFFER.0 + 1, BUFFER.1 + 2, BUFFER.2, block::AIR)),
        ("a top-row end", |w| w.set_block(BUFFER.0 + 1, BUFFER.1 + 3, BUFFER.2, block::AIR)),
        ("a slab in a post", |w| w.set_block(BUFFER.0 - 1, BUFFER.1 + 1, BUFFER.2, block::STONE_SLAB)),
        ("the cell above the buffer", |w| w.set_block(BUFFER.0, BUFFER.1 + 1, BUFFER.2, block::STONE)),
        ("the cell under the keystone", |w| w.set_block(BUFFER.0, BUFFER.1 + 2, BUFFER.2, block::STONE)),
        ("the lamp", |w| w.set_block(BUFFER.0 + 1, BUFFER.1, BUFFER.2 - 16, block::AIR)),
        ("the buffer's track", |w| w.set_block(BUFFER.0, BUFFER.1, BUFFER.2, block::AIR)),
        ("a branch off the run-up", |w| w.set_block(BUFFER.0 - 1, BUFFER.1, BUFFER.2 - 9, crate::rail::TRACK)),
        ("the keystone", |w| w.set_block(BUFFER.0, BUFFER.1 + 3, BUFFER.2, block::STONE)),
    ];
    for (name, break_it) in breaks {
        let (mut w, _, keystone) = rig();
        break_it(&mut w);
        assert_eq!(gates::layout_of(&w, keystone), None, "{name}");
    }
}

// ── A lending host: the server rolls the carts ──────────────────────

/// What a joiner was told of its rides into the Gate (packet 84): the keystones, in order.
fn gate_entered(client: &ChannelClientTransport) -> Vec<Cell> {
    let mut out = Vec::new();
    while let Some(pkt) = client.try_recv_from_server() {
        if let Some((PacketType::GateEntered, body)) = protocol::deserialize_header(&pkt) {
            out.push(protocol::safe_deserialize::<crate::gates_wire::GateEnteredPacket>(body).unwrap().keystone());
        }
    }
    out
}

/// The host's outbox events of a Gate ride, drained.
fn host_rides(host: &mut crate::sim_lend::OwnedSimParts) -> Vec<(usize, Cell)> {
    std::mem::take(&mut host.events)
        .into_iter()
        .filter_map(|e| match e {
            SimEvent::GateEntered { slot, keystone } => Some((slot, keystone)),
            _ => None,
        })
        .collect()
}

/// Seat joiner `slot` on a fresh cart at run-up cell 16 of `buffer` (in the host's ECS, which the server
/// borrows), set it off towards the arch, and roll the lent world until the cart parks. Returns the cart.
fn joiner_rides(hs: &mut crate::hosted_server::HostedServer, host: &mut crate::sim_lend::OwnedSimParts, slot: usize, buffer: Cell) -> hecs::Entity {
    let start = up(buffer, 16);
    let id = cart::spawn_cart(&mut host.ecs, start);
    let sp = &mut hs.server.players[slot];
    sp.riding = Some(id);
    assert_eq!(cart::dispatch_cart(&mut host.ecs, &mut host.world, start, TOWARDS_THE_ARCH), Some(id));
    crate::riding::mount(&mut host.ecs, id, &mut sp.ride);
    for _ in 0..RIDE_TICKS {
        host.lend_tick(hs);
        if host.ecs.get::<&cart::CartData>(id).unwrap().speed <= 0.0 {
            break;
        }
    }
    assert_eq!(host.ecs.get::<&cart::CartData>(id).unwrap().cell, buffer, "the cart parked under the arch");
    assert_eq!(hs.server.players[slot].riding, None, "the park ended the ride");
    id
}

/// D11 — walking through the arch does nothing: the joiner the line names walks the whole run-up into the
/// buffer and stands there, on a lending host, and hears nothing; the host's own seat walking it raises
/// nothing in its outbox. The control: the same joiner riding a cart over the run-up is told once, with the
/// keystone (packet 84).
#[test]
fn walking_through_the_arch_does_nothing() {
    let _g = WorldsRootGuard::new("gate-trigger-walk");
    let (mut hs, mut host) = start_lent("gate-trigger-walk");
    let buffer = (30, 120, -13);
    let keystone = build_arch(&mut host.world, buffer);
    let book = [contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, keystone, RIDER, &book);
    let (rider, out) = join(&mut hs, &mut host, RIDER, 1, false);
    let slot = out.seated().slot();
    let _ = gate_entered(&rider);
    for k in (0..=16).rev() {
        let at = up(buffer, k);
        let feet = Vec3::new(at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5);
        hs.server.players[slot].player.pos = feet;
        hs.server.players[0].player.pos = feet;
        for _ in 0..13 {
            host.lend_tick(&mut hs);
        }
    }
    for _ in 0..40 {
        host.lend_tick(&mut hs);
    }
    assert!(gate_entered(&rider).is_empty(), "walking through is no ride");
    assert!(host_rides(&mut host).is_empty(), "nor for the host's seat");
    joiner_rides(&mut hs, &mut host, slot, buffer);
    assert_eq!(gate_entered(&rider), vec![keystone], "riding the run-up in a cart is, once");
    assert!(host_rides(&mut host).is_empty(), "a joiner's ride is not the host's");
}

/// D3, D5, D11, S12d — on a lending host, a joiner on a cart through a working arch with a line is told of it
/// once (packet 84), whomever the line names: its own client decides what the ride means (home when the line
/// names it, on when the line runs to a contact of its own). The host's own seat riding it reaches the host's
/// client through the outbox (slot 0, the keystone), and no joiner hears of that.
#[test]
fn a_joined_rider_hears_every_working_arch_it_rides() {
    let _g = WorldsRootGuard::new("gate-trigger-joined");
    let (mut hs, mut host) = start_lent("gate-trigger-joined");
    let buffer = (30, 120, -13);
    let keystone = build_arch(&mut host.world, buffer);
    let book = [contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, keystone, RIDER, &book);
    let (named, out) = join(&mut hs, &mut host, RIDER, 1, false);
    let named_slot = out.seated().slot();
    let (other, out) = join(&mut hs, &mut host, OTHER, 2, false);
    let other_slot = out.seated().slot();
    let _ = (gate_entered(&named), gate_entered(&other));

    // S12d — the line does not name OTHER: OTHER is told it rode it, and nobody else is.
    let cart = joiner_rides(&mut hs, &mut host, other_slot, buffer);
    host.ecs.despawn(cart).unwrap();
    assert_eq!(gate_entered(&other), vec![keystone], "a line that is not theirs is told too (S12d)");
    assert!(gate_entered(&named).is_empty(), "nobody else hears of it");

    // The host's own seat rides it: its client hears, through the outbox; no joiner does.
    let start = up(buffer, 16);
    let cart = cart::spawn_cart(&mut host.ecs, start);
    let mut ride = crate::riding::RideState::default();
    assert_eq!(cart::dispatch_cart(&mut host.ecs, &mut host.world, start, TOWARDS_THE_ARCH), Some(cart));
    crate::riding::mount(&mut host.ecs, cart, &mut ride);
    for _ in 0..RIDE_TICKS {
        hs.server.lent_local_seats = vec![crate::sim_mobs::LocalSeat {
            slot: 0,
            mount: cart,
            input: Default::default(),
            ride,
            off: None,
        }];
        host.lend_tick(&mut hs);
        if host.ecs.get::<&cart::CartData>(cart).unwrap().speed <= 0.0 {
            break;
        }
    }
    assert_eq!(host_rides(&mut host), vec![(0, keystone)], "the host's seat, once, to its own client");
    assert!(gate_entered(&named).is_empty() && gate_entered(&other).is_empty(), "no joiner hears of the host's ride");
    host.ecs.despawn(cart).unwrap();

    // The named rider, a current contact: told once.
    let cart = joiner_rides(&mut hs, &mut host, named_slot, buffer);
    host.ecs.despawn(cart).unwrap();
    assert_eq!(gate_entered(&named), vec![keystone], "the line names them: told once");
    assert!(gate_entered(&other).is_empty());

    // Demoted (Ken): the line still names them but no longer for them (its lamp is not `LitForYou`); the ride
    // is told as any ride into a working arch is (S12d), and their client finds no way home in it.
    let demoted = [contact(RIDER, Tier::Ken), contact(OTHER, Tier::Kin)];
    push(&mut hs, &demoted, known());
    joiner_rides(&mut hs, &mut host, named_slot, buffer);
    assert_eq!(gate_entered(&named), vec![keystone], "told as any rider is");
    assert!(gate_entered(&other).is_empty());
}

/// Packet 84 as told (every field), and the connection's salt if a packet 83 carried it, drained.
fn rides_told(client: &ChannelClientTransport, salt: &mut Option<[u8; 32]>) -> Vec<crate::gates_wire::GateEnteredPacket> {
    let mut out = Vec::new();
    while let Some(pkt) = client.try_recv_from_server() {
        match protocol::deserialize_header(&pkt) {
            Some((PacketType::GateEntered, body)) => out.push(protocol::safe_deserialize(body).unwrap()),
            Some((PacketType::GateState, body)) => {
                *salt = Some(protocol::safe_deserialize::<crate::gates_wire::GateStatePacket>(body).unwrap().salt);
            }
            _ => {}
        }
    }
    out
}

/// S12d fix round 1 (review major: a stale destination) — packet 84 carries the line as the authority judges
/// it AT THE RIDE: the rider's own lamp and the line's tag under the connection's salt, from the line and the
/// host's contacts read then. A line retargeted, or a rider's standing revoked, is what the ride says, so the
/// client never dispatches from a packet 83 a beat old.
#[test]
fn a_ride_carries_the_line_as_it_stands_at_the_ride() {
    let _g = WorldsRootGuard::new("gate-trigger-snapshot");
    let (mut hs, mut host) = start_lent("gate-trigger-snapshot");
    let buffer = (30, 120, -13);
    let keystone = build_arch(&mut host.world, buffer);
    let book = [contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, keystone, RIDER, &book);
    let (rider, out) = join(&mut hs, &mut host, RIDER, 1, false);
    let slot = out.seated().slot();
    let mut salt = None;
    let _ = rides_told(&rider, &mut salt);
    let rider_p = super::gate_join::persona_of(RIDER);
    let other_p = super::gate_join::persona_of(OTHER);

    // The line names the rider: its way home.
    let cart = joiner_rides(&mut hs, &mut host, slot, buffer);
    host.ecs.despawn(cart).unwrap();
    let told = rides_told(&rider, &mut salt);
    let salt_seen = salt;
    let salt = hs.gate_salt_for_test(slot);
    assert!(salt_seen.is_none_or(|s| s == salt), "the salt packet 83 carried is the connection's");
    assert_eq!(told.len(), 1, "told once");
    assert_eq!((told[0].keystone(), told[0].lamp()), (keystone, gates::Lamp::LitForYou));
    assert_eq!(told[0].dest_tag, crate::gates_wire::dest_tag(&salt, &rider_p));

    // Retargeted to OTHER: the ride says so (Lit, OTHER's tag), whatever an older packet 83 said.
    set_line(&mut host.world, keystone, OTHER, &book);
    let cart = joiner_rides(&mut hs, &mut host, slot, buffer);
    host.ecs.despawn(cart).unwrap();
    let told = rides_told(&rider, &mut Some(salt));
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].lamp(), gates::Lamp::Lit, "not the rider's line any more");
    assert_eq!(told[0].dest_tag, crate::gates_wire::dest_tag(&salt, &other_p), "the line as it stands");
    assert_eq!(
        crate::gate_travel::far_ride(told[0].lamp(), Some((salt, told[0].dest_tag))),
        crate::gate_travel::FarRide::On(Some((salt, told[0].dest_tag))),
        "the client rides on, not home"
    );

    // Back to the rider, but its standing revoked (Ken): the ride is no way home.
    set_line(&mut host.world, keystone, RIDER, &book);
    push(&mut hs, &[contact(RIDER, Tier::Ken), contact(OTHER, Tier::Kin)], known());
    let cart = joiner_rides(&mut hs, &mut host, slot, buffer);
    host.ecs.despawn(cart).unwrap();
    let told = rides_told(&rider, &mut Some(salt));
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].lamp(), gates::Lamp::Lit, "a revoked rider is not told LitForYou");
    assert_ne!(crate::gate_travel::far_ride(told[0].lamp(), None), crate::gate_travel::FarRide::Home);
}

/// S12d fix round 1 — the client's dispatch is the ride's lamp: home only for `LitForYou`, on for `Lit` (with
/// the ride's tag), nothing for `Dark`.
#[test]
fn a_far_ride_dispatches_from_the_lamp_it_carried() {
    use crate::gate_travel::{far_ride, FarRide};
    let told = Some(([1; 32], [2; 32]));
    assert_eq!(far_ride(gates::Lamp::LitForYou, told), FarRide::Home);
    assert_eq!(far_ride(gates::Lamp::Lit, told), FarRide::On(told));
    assert_eq!(far_ride(gates::Lamp::Lit, None), FarRide::On(None));
    assert_eq!(far_ride(gates::Lamp::Dark, told), FarRide::Nothing);
}

// ── J3b-1 rulings (R-J3a-3, and every direction) ─────────────────────

/// R-J3a-3 — the run-up count starts again when a cart takes a rider: an EMPTY cart set off from the lamp's
/// cell and mounted part-way (here after it has rolled 8 cells) reaches the buffer with less than a whole
/// run-up ridden, and nothing is reported. The control: mounted before it sets off, it fires.
#[test]
fn mounting_a_moving_cart_starts_the_run_up_count_again() {
    let (mut w, mut ecs, keystone) = rig();
    let id = cart_at(&mut w, &mut ecs, run_up(16), false, TOWARDS_THE_ARCH);
    let mut got = Vec::new();
    for _ in 0..RIDE_TICKS {
        got.extend(cart::tick_carts(&mut ecs, &mut w));
        if data(&ecs, id).cell == run_up(8) && ecs.get::<&crate::entity::Ridden>(id).is_err() {
            assert!(data(&ecs, id).run_up >= 8, "the empty cart has counted the cells it rolled");
            ecs.insert_one(id, crate::entity::Ridden).unwrap();
        }
        if data(&ecs, id).speed <= 0.0 {
            break;
        }
    }
    assert!(ecs.get::<&crate::entity::Ridden>(id).is_ok(), "the rider got on part-way");
    assert_eq!(data(&ecs, id).cell, BUFFER, "and rode it into the buffer");
    assert!(got.is_empty(), "a rider who mounted a moving cart has not ridden the run-up");
    // The control: the same cart, ridden from the lamp's cell.
    assert!(send(&mut w, &mut ecs, id, AWAY).is_empty());
    assert_eq!(send(&mut w, &mut ecs, id, TOWARDS_THE_ARCH), vec![GateEntry { cart: id, keystone }], "ridden all the way");
}

/// S11b, S12a-12 — R-J3a-3: a dismount and a mount in one tick (no cart tick sees the cart empty) still start
/// the count again. A ridden cart set off from the lamp's cell has counted 15 cells at run-up cell 1; its
/// rider gets off and another gets on before the next tick, and the cart rolls on into the buffer: nothing
/// is reported (the new rider has not ridden the run-up). The control: the same ride with no remount fires.
#[test]
fn a_remount_in_one_tick_starts_the_run_up_count_again() {
    for remount in [true, false] {
        let (mut w, mut ecs, keystone) = rig();
        let id = cart_at(&mut w, &mut ecs, run_up(16), false, TOWARDS_THE_ARCH);
        let mut ride = crate::riding::RideState::default();
        crate::riding::mount(&mut ecs, id, &mut ride);
        let mut got = Vec::new();
        let mut swapped = false;
        for _ in 0..RIDE_TICKS {
            got.extend(cart::tick_carts(&mut ecs, &mut w));
            if !swapped && data(&ecs, id).cell == run_up(1) {
                swapped = true;
                assert!(data(&ecs, id).run_up >= 15, "the first rider has counted the run-up");
                if remount {
                    crate::riding::unmount(&mut ecs, id, &mut ride);
                    let mut next = crate::riding::RideState::default();
                    crate::riding::mount(&mut ecs, id, &mut next);
                }
            }
            if data(&ecs, id).speed <= 0.0 {
                break;
            }
        }
        assert!(swapped, "the cart reached run-up cell 1");
        assert_eq!(data(&ecs, id).cell, BUFFER, "the cart rolled into the buffer (remount {remount})");
        if remount {
            assert!(got.is_empty(), "a rider who got on at run-up cell 1 has not ridden the run-up");
        } else {
            assert_eq!(got, vec![GateEntry { cart: id, keystone }], "the control: ridden all the way, it fires");
        }
    }
}

/// S11b, S12a-11 — D11 sets a run-up's least length, not a greatest: a straight run-up of 70 cells, the lamp
/// beside its 70th (no lamp at 16), is a valid layout of 70 cells, and a ridden cart from the lamp's cell
/// fires once.
#[test]
fn a_long_run_up_works() {
    let (mut w, mut ecs, keystone) = rig();
    let (bx, by, bz) = BUFFER;
    w.set_block(bx + 1, by, bz - 16, block::AIR);
    for k in 17..=70 {
        let (x, y, z) = run_up(k);
        w.set_block(x, y, z, crate::rail::TRACK);
    }
    w.set_block(bx + 1, by, bz - 70, block::SIGNAL_LAMP);
    assert_eq!(
        gates::layout_of(&w, keystone),
        Some(gates::Layout { keystone, buffer: BUFFER, out: (0, -1), cells: 70 }),
        "a 70-cell run-up, its lamp beside the 70th"
    );
    assert_eq!(gates::lamp_cells(&w, keystone), vec![(bx + 1, by, bz - 70)], "the lamp is drawn there");
    let id = cart_at(&mut w, &mut ecs, run_up(70), true, TOWARDS_THE_ARCH);
    assert_eq!(roll(&mut w, &mut ecs, 8 * RIDE_TICKS), vec![GateEntry { cart: id, keystone }], "the long ride fires once");
    assert_eq!(data(&ecs, id).cell, BUFFER);
}

/// `build_arch` turned so the run-up leaves the buffer along `out` (`(dx, dz)`, one horizontal unit): posts
/// across the track, keystone at buffer + (0, 3, 0), the lamp beside run-up cell 16. Returns the keystone.
fn build_arch_facing(w: &mut World, (x, y, z): Cell, out: (i32, i32)) -> Cell {
    let across = (out.1, out.0);
    let at = |k: i32, s: i32| (x + out.0 * k + across.0 * s, z + out.1 * k + across.1 * s);
    for k in -2..=18 {
        for s in -2..=2 {
            let (cx, cz) = at(k, s);
            w.set_block(cx, y - 1, cz, block::STONE);
            for dy in 0..=5 {
                w.set_block(cx, y + dy, cz, block::AIR);
            }
        }
    }
    for k in 0..=16 {
        let (cx, cz) = at(k, 0);
        w.set_block(cx, y, cz, crate::rail::TRACK);
    }
    for s in [1, -1] {
        let (cx, cz) = at(0, s);
        for dy in 0..=3 {
            w.set_block(cx, y + dy, cz, block::STONE);
        }
    }
    w.set_block(x, y + 3, z, block::GATE_ARCH);
    let (lx, lz) = at(16, 1);
    w.set_block(lx, y, lz, block::SIGNAL_LAMP);
    (x, y + 3, z)
}

/// D11 — the trigger is the same whichever way the run-up runs (J3a rode -z only): for each of the four
/// horizontal directions the layout is valid, a ridden cart from the lamp's cell is reported once, and one set
/// off from run-up cell 15 is not.
#[test]
fn the_trigger_fires_in_every_run_up_direction() {
    for out in [(0, -1), (0, 1), (1, 0), (-1, 0)] {
        let buffer = (0, 70, 0);
        let cell = |k: i32| (buffer.0 + out.0 * k, buffer.1, buffer.2 + out.1 * k);
        let inward = Vec3::new(-out.0 as f32, 0.0, -out.1 as f32);
        let mut w = World::new();
        let keystone = build_arch_facing(&mut w, buffer, out);
        let layout = gates::layout_of(&w, keystone).unwrap_or_else(|| panic!("the arch facing {out:?} is laid out"));
        assert_eq!((layout.out, layout.cells), (out, 16), "facing {out:?}");
        gates::set_line(&mut w, keystone, NAMED).unwrap();
        let mut ecs = hecs::World::new();
        let id = cart_at(&mut w, &mut ecs, cell(16), true, inward);
        assert_eq!(roll(&mut w, &mut ecs, RIDE_TICKS), vec![GateEntry { cart: id, keystone }], "a whole run-up facing {out:?}");
        assert_eq!(data(&ecs, id).cell, buffer, "parked under the arch facing {out:?}");
        let mut ecs = hecs::World::new();
        cart_at(&mut w, &mut ecs, cell(15), true, inward);
        assert!(roll(&mut w, &mut ecs, RIDE_TICKS).is_empty(), "from run-up cell 15 facing {out:?}");
    }
}

/// D5, R-J3b2-3, J4 — what each Signal Lamp draws (`gate_lamp`): in a world this machine owns, the working
/// arch's lamp in the look the departure check gives it (green or red; none when it says dark), and a line
/// that is not the working one draws nothing; when the working arch goes, the next line's lamp takes the look.
/// A joined client draws what the authority told it, at the lamp block of the told arch in its own chunks
/// (`Lit` amber, `LitForYou` green), and nothing for an arch told `Dark` or whose layout it cannot see. A
/// world that does not keep (a `--no-lend` host's, a joined client's own) draws no lamp of its own.
#[test]
fn the_signal_lamp_draws_the_working_arch_or_what_the_host_told() {
    use crate::gate_lamp::{self, Look};
    use crate::gates::Lamp;
    use crate::gates_wire::{ArchView, GateStatePacket, RemoteGates};
    let (mut w, _, keystone) = rig();
    let lamp = (BUFFER.0 + 1, BUFFER.1, BUFFER.2 - 16);
    assert_eq!(gates::lamp_cells(&w, keystone), vec![lamp], "the lamp beside the run-up's first cell");
    assert_eq!(gate_lamp::own_world(&w, |_| Some(Look::Green)), vec![(lamp, Look::Green)], "the working arch's lamp, green");
    assert_eq!(gate_lamp::own_world(&w, |_| Some(Look::Red)), vec![(lamp, Look::Red)], "or red");
    assert!(gate_lamp::own_world(&w, |_| None).is_empty(), "or dark, as the departure check says");
    let second_buffer = (BUFFER.0 + 20, BUFFER.1, BUFFER.2);
    let second = build_arch(&mut w, second_buffer);
    gates::set_line(&mut w, second, NAMED).unwrap();
    assert_eq!(gate_lamp::own_world(&w, |_| Some(Look::Green)), vec![(lamp, Look::Green)], "a second line is dark: one line runs from here");
    w.set_block(keystone.0, keystone.1, keystone.2, block::STONE);
    let second_lamp = (second_buffer.0 + 1, second_buffer.1, second_buffer.2 - 16);
    assert_eq!(gate_lamp::own_world(&w, |_| Some(Look::Green)), vec![(second_lamp, Look::Green)], "the working arch passed on, and its lamp with it");
    w.plan_keep.set_role(crate::plan_keep::KeepRole::Off);
    assert!(gate_lamp::own_world(&w, |_| Some(Look::Green)).is_empty(), "a world that does not keep has no working arch: its lamps are dark");

    // A joined client: its world holds the arch's blocks and no line; the authority tells it the lamp.
    let mut client = World::new();
    client.plan_keep.set_role(crate::plan_keep::KeepRole::Off);
    let keystone = build_arch(&mut client, BUFFER);
    let elsewhere = (BUFFER.0 + 40, BUFFER.1, BUFFER.2);
    let view = |k: Cell, lamp: Lamp| ArchView { x: k.0, y: k.1, z: k.2, lamp: lamp.to_wire(), has_line: true, dest_tag: [0; 32] };
    let mut told = RemoteGates::default();
    assert!(gate_lamp::own_world(&client, |_| Some(Look::Green)).is_empty() && gate_lamp::joined(&client, &told, |_| None).is_empty(), "told nothing: dark");
    told.receive(GateStatePacket { seq: 1, full: true, arches: vec![view(keystone, Lamp::LitForYou), view(elsewhere, Lamp::Lit)], gone: vec![], salt: [0; 32] });
    assert_eq!(gate_lamp::joined(&client, &told, |_| None), vec![(lamp, Look::Green)], "as told, at the lamp block (an arch it cannot see draws nothing)");
    assert_eq!(told.at(keystone), (Lamp::LitForYou, true));
    told.receive(GateStatePacket { seq: 2, full: false, arches: vec![view(keystone, Lamp::Lit)], gone: vec![], salt: [0; 32] });
    assert_eq!(gate_lamp::joined(&client, &told, |_| None), vec![(lamp, Look::Amber)], "the next telling: lit, not for you");
    told.receive(GateStatePacket { seq: 3, full: false, arches: vec![view(keystone, Lamp::Dark)], gone: vec![], salt: [0; 32] });
    assert!(gate_lamp::joined(&client, &told, |_| None).is_empty(), "told dark: nothing drawn");
}

/// D3, D10 (m8) — on a lending host only the host's own seat (local seat 0) rides out: a second screen seat
/// (local seat 1) riding the run-up into the working arch raises nothing in the outbox, and no joiner hears
/// of it. The control: seat 0 on the same ride is reported once.
#[test]
fn a_second_screen_seat_rides_out_nowhere() {
    let _g = WorldsRootGuard::new("gate-trigger-second-seat");
    let (mut hs, mut host) = start_lent("gate-trigger-second-seat");
    let buffer = (30, 120, -13);
    let keystone = build_arch(&mut host.world, buffer);
    let book = [contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, keystone, RIDER, &book);
    let (named, out) = join(&mut hs, &mut host, RIDER, 1, false);
    let _ = out.seated();
    let _ = gate_entered(&named);
    for (slot, want) in [(1, vec![]), (0, vec![(0, keystone)])] {
        let start = up(buffer, 16);
        let cart = cart::spawn_cart(&mut host.ecs, start);
        let mut ride = crate::riding::RideState::default();
        assert_eq!(cart::dispatch_cart(&mut host.ecs, &mut host.world, start, TOWARDS_THE_ARCH), Some(cart));
        crate::riding::mount(&mut host.ecs, cart, &mut ride);
        for _ in 0..RIDE_TICKS {
            hs.server.lent_local_seats =
                vec![crate::sim_mobs::LocalSeat { slot, mount: cart, input: Default::default(), ride, off: None }];
            host.lend_tick(&mut hs);
            if host.ecs.get::<&cart::CartData>(cart).unwrap().speed <= 0.0 {
                break;
            }
        }
        assert_eq!(host.ecs.get::<&cart::CartData>(cart).unwrap().cell, buffer, "seat {slot}: the cart parked under the arch");
        assert_eq!(host_rides(&mut host), want, "seat {slot}: only the host's own seat rides out");
        assert!(gate_entered(&named).is_empty(), "seat {slot}: no joiner hears of it");
        host.ecs.despawn(cart).unwrap();
    }
}

/// What a rider's client has been sent since the last read: its rides (packet 84) and its GateState
/// packets (83), each kept in `states` so the client's own map can read the lamp.
fn read_rider(client: &ChannelClientTransport, states: &mut Vec<crate::gates_wire::GateStatePacket>) -> Vec<Cell> {
    let mut entered = Vec::new();
    while let Some(pkt) = client.try_recv_from_server() {
        match protocol::deserialize_header(&pkt) {
            Some((PacketType::GateEntered, body)) => {
                entered.push(protocol::safe_deserialize::<crate::gates_wire::GateEnteredPacket>(body).unwrap().keystone())
            }
            Some((PacketType::GateState, body)) => states.push(protocol::safe_deserialize(body).expect("a GateState decodes")),
            _ => {}
        }
    }
    entered
}

/// The lamp at `cell` as the client's own map reads the GateState packets it was sent.
fn lamp_told(states: &[crate::gates_wire::GateStatePacket], cell: Cell) -> (gates::Lamp, bool) {
    let mut m = crate::gates_wire::RemoteGates::default();
    for p in states {
        m.receive(p.clone());
    }
    m.at(cell)
}

/// S11b G3a (S12a-04, packets 83 and 84) — the lamp a seated rider is told and the notice of its ride are
/// judged on the host's book as its files hold it NOW, as D6 judges a join: the host's book on disk (an install
/// store on a temporary root) demotes the rider (Kin to Ken) after the last push and before the next, and the
/// rider is told the lamp `Lit` (not for them) on the next beat; S12d, its next ride is told as any rider's
/// is (the lamp says it is not theirs). The control: with the files as pushed, `LitForYou`, and its ride told once.
#[test]
fn a_revoke_on_disk_not_yet_pushed_darkens_the_lamp_and_silences_the_ride() {
    use crate::gates::Lamp;
    let _g = WorldsRootGuard::new("gate-trigger-revoked-on-disk");
    let (mut hs, mut host) = start_lent("gate-trigger-revoked-on-disk");
    let buffer = (30, 120, -13);
    let keystone = build_arch(&mut host.world, buffer);
    let root = std::env::temp_dir().join(format!("axenstax-revoked-on-disk-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&root);
    let stores = crate::persona_store::Stores::install_at(root.clone());
    let mirror = stores.contacts_mirror().expect("the install store has a mirror");
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    let book = [contact(RIDER, Tier::Kin)];
    crate::contacts::save_mirror(&mirror, &book).expect("write the host's book");
    hs.book_source = crate::persona_store::BookSource::Install(root.clone());
    push(&mut hs, &book, known());
    // The host's files are read for real (the household given, so no other test's counts).
    hs.set_line_reader_for_test(Box::new(|source, letters| {
        crate::gates_host::read_line_contacts_with(source, &crate::online_admission::Approvals::NotNeeded, letters)
    }));
    let (rider, out) = join(&mut hs, &mut host, RIDER, 1, false);
    let slot = out.seated().slot();
    hs.hold_column_for_test(slot, (keystone.0.div_euclid(16), keystone.2.div_euclid(16)));
    // The line is set once the rider is seated, so the lamp reaches it as a change on the beat (the join's own
    // snapshot is read by the join).
    set_line(&mut host.world, keystone, RIDER, &book);
    let mut states = Vec::new();
    for _ in 0..25 {
        host.lend_tick(&mut hs);
    }
    let _ = read_rider(&rider, &mut states);
    assert_eq!(lamp_told(&states, keystone), (Lamp::LitForYou, true), "control: the line names a current contact");
    let cart = joiner_rides(&mut hs, &mut host, slot, buffer);
    host.ecs.despawn(cart).unwrap();
    assert_eq!(read_rider(&rider, &mut states), vec![keystone], "control: its ride is told once");

    // Demoted on disk, not pushed.
    crate::contacts::save_mirror(&mirror, &[contact(RIDER, Tier::Ken)]).expect("the host's book changes on disk");
    assert!(hs.line_contacts_for_test().holds(&super::gate_join::persona_of(RIDER)), "the last push still counts them");
    for _ in 0..25 {
        host.lend_tick(&mut hs);
    }
    let _ = read_rider(&rider, &mut states);
    assert_eq!(lamp_told(&states, keystone), (Lamp::Lit, true), "the lamp is no longer lit for them");
    joiner_rides(&mut hs, &mut host, slot, buffer);
    let told = read_rider(&rider, &mut states);
    let _ = std::fs::remove_dir_all(&root);
    // S12d — the ride is told as any ride into a working arch is; the lamp above says it is not theirs, so
    // their client finds no way home in it.
    assert_eq!(told, vec![keystone], "a ride after the revoke is told as any rider's: {told:?}");
}
