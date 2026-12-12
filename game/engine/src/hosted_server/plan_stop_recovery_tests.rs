//! Roadmap §3. A signed Mirror builder changes the landing in a Survival village.
//! The two Plans use the real upload and build path. Dispatch chest clicks and
//! stops between beats so a refusal cannot hide a change behind the next stamp.

use super::*;
use crate::block::{AIR, CHEST, DIRT, GLASS, GRANITE, STONE};
use crate::chest::ChestData;
use crate::container_window::{self, ContainerClick, ContainerMut, PlayerSlots};
use crate::window::{self, ClickCtx, WindowMut};

fn cell(rx: u8, ry: u8, rz: u8, block_id: u16) -> CapturedCell {
    CapturedCell {
        rx,
        ry,
        rz,
        block_id,
        meta: 0,
    }
}

fn pier() -> (Vec<u8>, [u8; 32]) {
    let cells = (0..8).flat_map(|y| {
        [
            cell(0, y, 0, STONE),
            cell(1, y, 0, GRANITE),
            cell(2, y, 0, GLASS),
        ]
    });
    body_of((3, 1, 8), cells.collect())
}

fn arch() -> (Vec<u8>, [u8; 32]) {
    let posts = (0..6).flat_map(|y| [cell(0, y, 0, GRANITE), cell(0, y, 2, GLASS)]);
    body_of((1, 3, 6), posts.chain([cell(0, 5, 1, GRANITE)]).collect())
}

/// Predict the shift-click on the opened mirror and submit its claims to the
/// authority. Never give the builder replacement materials after the start.
fn withdraw(hs: &mut HostedServer, slot: usize, index: usize) {
    let sp = &hs.server.players[slot];
    let mut bag = crate::window_events::effective_window(sp);
    let mut chest = hs
        .server
        .world
        .chest_at(sp.open_container.unwrap().into())
        .unwrap()
        .clone();
    let before = PlayerSlots::of(&bag.inv, &bag.armour, &bag.offhand, &bag.cursor, &bag.grid);
    let mut view = WindowMut {
        inv: &mut bag.inv,
        armour: &mut bag.armour,
        offhand: &mut bag.offhand,
        cursor: &mut bag.cursor,
        grid: &mut bag.grid,
        container: Some(ContainerMut::Chest(&mut chest)),
    };
    let click = ContainerClick::Withdraw {
        slot: index,
        all: true,
    };
    let ctx = ClickCtx::new(false, sp.station, sp.player.eye_pos(), |_| AIR).with_shared(true);
    let applied = container_window::apply_container(&mut view, &click, &ctx);
    assert!(applied.result.ok());
    let claims = container_window::claim_slots(&click, &applied.touched)
        .into_iter()
        .map(|at| (at, before.wire(at).unwrap()))
        .collect();
    let packet = protocol::WindowOpPacket {
        op_seq: sp.last_window_op_seq + 1,
        op: protocol::WireWindowOp::Container(click),
        digest: window::digest(&view, sp.station),
        events_applied: sp.window_events.last_number(),
        touched: applied.touched,
        claims,
        client_ok: true,
    };
    hs.handle_window_op(slot, &packet);
    let sp = &hs.server.players[slot];
    assert_eq!(sp.possession.container_refused, 0);
    assert_eq!(sp.possession.container_corrected, 0);
    assert_eq!(sp.possession.window_mismatch, 0);
    assert_eq!(
        hs.server.world.chest_at(sp.open_container.unwrap().into()),
        Some(&chest)
    );
}

fn stop(hs: &mut HostedServer, u: &Up, seq: u32, ticket: [u8; 16]) -> Option<ItemNote> {
    hs.handle_item_action(
        u.j.slot,
        &protocol::ItemActionPacket {
            seq,
            action: protocol::ItemAction::PlanStop { ticket },
            events_applied: hs.server.players[u.j.slot].window_events.applied_number(),
            hand: crate::hands::Hand::Main,
        },
    );
    let outcome = u.outcomes.lock().unwrap().pop().expect("the Stop reply");
    assert_eq!(outcome.seq, seq);
    assert_eq!((outcome.consume_held, outcome.window_event), (0, 0));
    refused(&outcome)
}

/// All six decisions on the first two courses, plus the untouched upper
/// courses. An ordinary storage chest has taken the second granite cell.
fn check_landing(hs: &HostedServer, [x, y, z]: [i32; 3], builder: &AuthorKey) {
    let w = &hs.server.world;
    for dy in 1..=8 {
        for (dx, block) in [(0, STONE), (1, GRANITE), (2, GLASS)] {
            let at = (x + dx, y + dy, z);
            if dx == 1 && dy == 2 {
                assert_eq!(w.get_block(at.0, at.1, at.2), CHEST);
                assert_eq!(
                    w.chest_at(at).unwrap().slots[0],
                    Some(ItemStack::new_block(DIRT, 3))
                );
            } else if dy <= 2 {
                assert_eq!(w.get_block(at.0, at.1, at.2), block);
                assert_eq!(w.author_at(at.0, at.1, at.2), Some(builder));
                assert_eq!(w.is_free_cell(at.0, at.1, at.2), block == STONE);
            } else {
                assert_eq!(w.get_block(at.0, at.1, at.2), AIR);
            }
        }
    }
    assert!(
        !hs.server
            .ecs
            .query::<&crate::entity::ItemEntity>()
            .iter()
            .any(|(_, item)| matches!(
                item.stack.item,
                crate::item::Item::Block(STONE | GLASS | GRANITE)
            ))
    );
}

fn start_blocked_pier(hs: &mut HostedServer, u: &mut Up, a: [i32; 3]) -> [ItemStack; 2] {
    let slot = u.j.slot;
    let [x, y, z] = a;
    give(hs, slot, GRANITE, 8);
    give(hs, slot, GLASS, 8);
    let (marker, rows) = quote_with(hs, u, 1, a, 0, 0, pier()).expect("clear site");
    assert_eq!(rows.len(), 2);
    assert!(
        rows.contains(&(GRANITE, 8)) && rows.contains(&(GLASS, 8)),
        "stone is free here"
    );
    let out = press(hs, u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert_eq!((held(hs, slot, GRANITE), held(hs, slot, GLASS)), (0, 0));

    // Interpose storage after the placement check. Let the ordinary build
    // pass the obstruction at index four, with another paid stamp after it.
    let obstruction = (x + 1, y + 2, z);
    assert!(anchor_at(hs, a).unwrap().placed_index <= 4);
    hs.server
        .world
        .set_block(obstruction.0, obstruction.1, obstruction.2, CHEST);
    let mut store = ChestData::new();
    store.slots[0] = Some(ItemStack::new_block(DIRT, 3));
    hs.server.world.insert_chest(obstruction, store);
    for _ in 0..80 {
        if anchor_at(hs, a).unwrap().placed_index >= 6 {
            break;
        }
        run(hs, &mut [u], 1);
    }
    let job = anchor_at(hs, a).unwrap();
    assert_eq!(job.placed_index, 6);
    let unspent = [
        ItemStack::new_block(GLASS, 6),
        ItemStack::new_block(GRANITE, 7),
    ];
    assert_eq!(job.locked_materials, unspent);

    unspent
}

fn redraw(hs: &mut HostedServer, u: &mut Up, a: [i32; 3], chest: [i32; 3], ticket: [u8; 16]) {
    let slot = u.j.slot;
    let [x, y, z] = a;
    let builder = key_of(hs, slot);
    let returned = hs.server.world.chest_at(chest.into()).unwrap().clone();
    // The original landing is still occupied. Move the new arch one block
    // along and confirm the builder must collect the materials first.
    assert_eq!(
        quote_with(hs, u, 1, a, 0, 0, arch()),
        Err(UploadRefusal::Placement)
    );
    let b = [x, y, z + 1];
    let (marker, rows) = quote_with(hs, u, 2, b, 0, 0, arch()).expect("redrawn site");
    assert_eq!(rows.len(), 2);
    assert!(rows.contains(&(GRANITE, 7)) && rows.contains(&(GLASS, 6)));
    let out = press(hs, u, 2, 2, b, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::NeedsMaterials));
    assert!(anchor_at(hs, b).is_none());
    assert_eq!(hs.server.world.chest_at(chest.into()), Some(&returned));
    hs.open_joiner_container(slot, chest);
    withdraw(hs, slot, 0);
    withdraw(hs, slot, 1);
    assert_eq!((held(hs, slot, GRANITE), held(hs, slot, GLASS)), (7, 6));
    let (marker, rows) = quote_with(hs, u, 3, b, 0, 0, arch()).expect("fresh quote");
    let out = press(hs, u, 3, 3, b, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert_eq!((held(hs, slot, GRANITE), held(hs, slot, GLASS)), (0, 0));
    assert_eq!(hs.server.world.authors.starter(b.into()), Some(&builder));
    let fresh = open_stop(hs, slot, chest);
    assert_eq!(stop(hs, u, 4, ticket), Some(ItemNote::LookAgain));
    assert_eq!(
        hs.server.players[slot].container_sent.plan_stops[0]
            .unwrap()
            .offer
            .ticket,
        fresh
    );
    assert!(anchor_at(hs, b).is_some());
    for _ in 0..180 {
        if anchor_at(hs, b).is_none() {
            break;
        }
        run(hs, &mut [u], 1);
    }
    let w = &hs.server.world;
    assert!(anchor_at(hs, b).is_none());
    assert_eq!(w.plan_builds.ideas_total(), (1, 1));
    assert_eq!(w.get_block(x, y + 1, z + 2), crate::block::ARCHITECT_PLAQUE);
    for dy in 1..=6 {
        assert_eq!(w.get_block(x, y + dy, z + 1), GRANITE);
        assert_eq!(w.get_block(x, y + dy, z + 3), GLASS);
    }
    assert_eq!(w.get_block(x, y + 6, z + 2), GRANITE);
    assert!(
        w.chest_at(chest.into()).unwrap().slots[..2]
            .iter()
            .all(Option::is_none)
    );
    assert_eq!((held(hs, slot, GRANITE), held(hs, slot, GLASS)), (0, 0));
    check_landing(hs, a, &builder);
}

#[test]
fn stop_a_blocked_pier_once_and_reuse_only_the_paid_remainder_after_restart() {
    let (_root, mut hs, guest, guest_slot) = rig("stop-redraw", false);
    let mut u = another(&mut hs, guest_slot, 9);
    let slot = u.j.slot;
    let builder = key_of(&hs, slot);
    let a = site(&mut hs, slot);
    village(&mut hs, a, None);
    let chest = chest_beside(&mut hs, slot);
    hs.server
        .world
        .chest_at_mut(chest.into())
        .unwrap()
        .slots
        .fill(Some(ItemStack::new_block(DIRT, 64)));
    let unspent = start_blocked_pier(&mut hs, &mut u, a);
    check_landing(&hs, a, &builder);

    hs.open_joiner_container(guest_slot, chest);
    let visitor = &hs.server.players[guest_slot];
    assert_eq!(visitor.open_container, Some(chest));
    assert!(
        visitor
            .container_sent
            .plan_stops
            .iter()
            .all(Option::is_none)
    );
    for index in 0..2 {
        // Full, then room for just one kind. A partial insert must roll back.
        let ticket = open_stop(&mut hs, slot, chest);
        let before = snapshot(&hs, a);
        let job = hs.server.world.authors.job_for(a.into(), &builder).unwrap();
        let contents = hs.server.world.chest_at(chest.into()).unwrap().clone();
        assert_eq!(
            hs.serve_plan_stop(guest_slot, ticket),
            Err(ItemNote::LookAgain)
        );
        assert_eq!(
            stop(&mut hs, &u, 3 + index * 2, ticket),
            Some(ItemNote::InventoryFull)
        );
        assert_eq!(snapshot(&hs, a), before);
        assert_eq!(hs.server.world.chest_at(chest.into()), Some(&contents));
        assert_eq!(
            hs.server.world.authors.job_for(a.into(), &builder),
            Some(job)
        );
        check_landing(&hs, a, &builder);
        withdraw(&mut hs, slot, index as usize);
        assert_eq!(
            stop(&mut hs, &u, 4 + index * 2, ticket),
            Some(ItemNote::LookAgain)
        );
    }

    let ticket = open_stop(&mut hs, slot, chest);
    assert_eq!(stop(&mut hs, &u, 7, ticket), None);
    assert_eq!(stop(&mut hs, &u, 8, ticket), Some(ItemNote::LookAgain));
    let returned = hs.server.world.chest_at(chest.into()).unwrap().clone();
    assert_eq!(returned.slots[..2], unspent.map(Some));
    assert!(
        returned.slots[2..]
            .iter()
            .all(|s| *s == Some(ItemStack::new_block(DIRT, 64)))
    );
    assert!(anchor_at(&hs, a).is_none());
    assert!(hs.server.world.authors.starter(a.into()).is_none());
    assert!(hs.server.world.plan_builds.is_empty());
    check_landing(&hs, a, &builder);

    // A real generation with the connected builder's record, followed by a
    // fresh authority and connection. No open chest or ticket is restored.
    let (name, seed) = (hs.server.world_name.clone(), hs.server.biome_gen.seed);
    hs.server
        .try_save()
        .expect("save both chest and debited bag");
    drop(u);
    drop(guest);
    drop(hs);
    let mut hs = HostedServer::start(
        0,
        name,
        seed,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
    )
    .unwrap();
    let mut j = Joiner::join_signed(&mut hs, 2, [9; 32]);
    crate::test_integration::places_joined::settle(&mut j, &mut hs);
    let mut u = Up::tap(&mut hs, j);
    let slot = u.j.slot;
    assert_eq!(key_of(&hs, slot), builder);
    assert_eq!(held(&hs, slot, DIRT), 128, "the two withdrawals came back");
    assert_eq!((held(&hs, slot, GRANITE), held(&hs, slot, GLASS)), (0, 0));
    assert!(hs.server.players[slot].open_container.is_none());
    hs.open_joiner_container(slot, chest);
    assert_eq!(hs.server.players[slot].open_container, Some(chest));
    assert!(
        hs.server.players[slot]
            .container_sent
            .plan_stops
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(stop(&mut hs, &u, 1, ticket), Some(ItemNote::LookAgain));
    assert!(anchor_at(&hs, a).is_none());
    assert!(hs.server.world.authors.starter(a.into()).is_none());
    assert!(hs.server.world.plan_builds.is_empty());
    assert_eq!(hs.server.world.chest_at(chest.into()), Some(&returned));
    check_landing(&hs, a, &builder);

    redraw(&mut hs, &mut u, a, chest, ticket);
}
