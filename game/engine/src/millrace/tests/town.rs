//! Return to the Crossing after the maker has left. The clock, old stock and earlier
//! rungs are accelerated here only. The mill must make the last unit, and someone
//! still has to walk into the Place before stone can become plentiful.

use super::*;
use crate::authorship::AuthorKey;
use crate::hosted_server::{EditRefusal, HostedServer, RemoteTransport};
use crate::inventory::Inventory;
use crate::item::Item;
use crate::places::boons::{Material, boons_at};
use crate::places::state::{PlaceKey, RungState, Stage};
use crate::protocol;
use crate::test_integration::places_joined::{edit, settle, wire};
use crate::test_integration::push_joiner::Joiner;

#[cfg(target_os = "linux")]
mod pressure;

const FOLDER: &str = "millrace-return";
const DESIGNER: AuthorKey = AuthorKey::Local(1);
const TOWN: PlaceKey = PlaceKey::new(12, -18);
const STONE: usize = Rung::Stone.index();
// Either side of z = -208, the southern edge of the Place's last chunk.
const OUTSIDE: Cell = (0, 0, 6);
const INSIDE: Cell = (0, 0, 7);
const BOARD: Cell = (1, 0, 7);

pub(super) fn prepare() -> TestHost {
    let mut h = start();
    let s = &mut h.server;
    let (mut meta, _) = new_world();
    meta.display_name = "Millrace Return".into();
    meta.mobs_enabled = false;
    meta.time_lock = "day".into();
    s.world_name = FOLDER.into();
    s.world.apply_meta_rules(&meta);
    s.pop_secret = meta.pop_secret.unwrap();
    save::save_world_meta(FOLDER, &meta).unwrap();
    s.players[0].player.pos = feet(START);
    s.players[0].spawn_pos = feet(START);

    // The absent second seat left a walkable lane and two adjacent holes beside it.
    for at in [BOARD, (1, 0, 8), (0, 0, 4), (0, 0, 5), (0, 0, 8)] {
        let (x, y, z) = cell(at);
        s.world
            .place_player_block_as(x, y, z, block::OAK_PLANKS, Some(&DESIGNER));
    }
    assert_eq!(read(&s.world, OUTSIDE), block::AIR);
    assert_eq!(read(&s.world, INSIDE), block::AIR);

    s.world.generate_column(12, -18, &s.biome_gen);
    let hearth = (200, s.biome_gen.surface_y(200, -280) + 1, -280);
    place_hearth(&mut s.world, hearth, &DESIGNER).unwrap();
    let p = s.world.places.places.get_mut(&TOWN).unwrap();
    p.life = 800;
    p.life_known = true;
    p.was_alive = true;
    p.rungs.fill(RungState {
        progress: FULL,
        plentiful: true,
    });
    // A Town that lost its stone supply is one step away from regaining it.
    p.rungs[STONE] = RungState {
        progress: FULL - 1,
        plentiful: false,
    };
    assert_eq!(p.stage(), Stage::Camp);

    let start = places::step::tide_span(places::step::unit_ticks(s.world.pace).unwrap());
    s.world.places.lived_ticks = start;
    let (x, y, z) = cell(STOPPER);
    s.world.set_block(x, y, z, block::AIR);
    s.water.notify_block_removed(x, y, z, &s.world);
    for _ in 0..8 {
        s.water.tick_spread(&mut s.world);
    }
    run_mill(&mut s.world, &s.registry, start, 320);
    // Leave a small sample from this very mill in the bothy for a newcomer.
    let sample = s.world.chest_at_mut(cell(OUTPUT)).unwrap().slots[0]
        .take()
        .unwrap();
    assert!(sample.count >= 2);
    s.world.chest_at_mut(cell(STORE)).unwrap().slots[5] = Some(sample);
    let slots = &mut s.world.chest_at_mut(cell(OUTPUT)).unwrap().slots;
    slots.fill(Some(ItemStack::new_block(block::COBBLESTONE, 64)));
    slots[0].as_mut().unwrap().count -= 1;
    run_mill(&mut s.world, &s.registry, start + 320, 120);
    let stamp = s.world.places.machines[&cell(MILL)]
        .last_output_tick
        .unwrap();
    assert!(stamp > start + 320);
    s.tick_counter = stamp + works::WORKING_TICKS + 100;
    assert_stock(&s.world, s.tick_counter);
    s.try_save().unwrap();
    h
}

fn assert_stock(w: &World, now: u64) {
    assert!(!works::is_working(&w.places.machines[&cell(MILL)], now));
    assert!(
        w.chest_at(cell(OUTPUT))
            .unwrap()
            .slots
            .iter()
            .all(|s| *s == Some(ItemStack::new_block(block::COBBLESTONE, 64)))
    );
}

fn assert_town(w: &World, now: u64) {
    let p = &w.places.places[&TOWN];
    assert_eq!(p.founder, Some(DESIGNER));
    assert_eq!(p.capacity[STONE], 3);
    assert!(p.stocked);
    assert_eq!(p.stage(), Stage::Town);
    let (x, _, z) = cell(INSIDE);
    let inside = boons_at(&w.places, w.pace, x, z);
    assert!(inside.fed && inside.safe && inside.free.contains(Material::Stone));
    let (x, _, z) = cell(OUTSIDE);
    assert_eq!(boons_at(&w.places, w.pace, x, z), Default::default());
    assert_stock(w, now);
}

pub(super) fn local() -> TestHost {
    let mut s = crate::server::GameServer::new(1, FOLDER.into(), SEED);
    s.initial_load_generating(false).unwrap();
    TestHost::adopt(s)
}

fn assert_repairs(w: &World, by: &AuthorKey) {
    for (at, free) in [(INSIDE, true), (OUTSIDE, false)] {
        let (x, y, z) = cell(at);
        assert_eq!(w.get_block(x, y, z), block::COBBLESTONE);
        assert!(w.is_placed(x, y, z));
        assert_eq!(w.author_at(x, y, z), Some(by));
        assert_eq!(w.is_free_cell(x, y, z), free);
    }
}

fn cobble(inv: &Inventory) -> u8 {
    let stack = inv.slot(0).unwrap();
    assert_eq!(stack.item, Item::Block(block::COBBLESTONE));
    assert!(
        !inv.slots_iter()
            .skip(1)
            .flatten()
            .any(|other| other.item == stack.item)
    );
    stack.count
}

#[test]
fn a_full_mill_needs_power_to_restore_the_town_and_a_local_repair_survives_reopening() {
    let _root = save::WorldsRootGuard::new("millrace-return-local");
    drop(prepare());
    let mut cut = local();
    let (x, y, z) = cell((9, -2, 16));
    cut.break_power_block(x, y, z);
    cut.tick(40);
    assert!(!power::is_block_powered(cut.world(), cell(MILL)));
    cut.teleport_player(0, feet((1, 1, 8)));
    cut.tick(40);
    let p = &cut.world().places.places[&TOWN];
    assert_stock(cut.world(), cut.server.tick_counter);
    assert_eq!(p.capacity[STONE], 0);
    assert!(!p.stocked && !p.rungs[STONE].plentiful);
    assert!(p.rungs[STONE].progress < FULL - 1);
    drop(cut);

    // Reopen the identical save with its cable intact. Take the sample and pick.
    let mut h = local();
    h.tick(40);
    assert!(power::is_block_powered(h.world(), cell(MILL)));
    for (slot, source) in [(0, 5), (1, 2)] {
        let stack = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[source].take();
        h.server.players[0].inventory.set_slot(slot, stack);
    }
    let count = cobble(&h.server.players[0].inventory);
    h.teleport_player(0, feet((1, 1, 8)));
    h.tick(40);
    assert_town(h.world(), h.server.tick_counter);
    for (at, free) in [(INSIDE, true), (OUTSIDE, false)] {
        assert_eq!(
            h.place_held(Hand::Main, cell(at), &AuthorKey::Local(0)),
            Some((block::COBBLESTONE, free))
        );
        assert_eq!(
            cobble(&h.server.players[0].inventory),
            if free { count } else { count - 1 }
        );
    }
    h.server.try_save().unwrap();
    drop(h);
    let mut h = local();
    assert_repairs(h.world(), &AuthorKey::Local(0));
    h.server.players[0].hotbar_slot = 1;
    assert!(h.break_held(cell(INSIDE)).drops.is_empty());
    assert_eq!(cobble(&h.server.players[0].inventory), count - 1);
    assert!(!h.break_held(cell(OUTSIDE)).drops.is_empty());
    assert_eq!(cobble(&h.server.players[0].inventory), count);
}

fn dedicated() -> HostedServer {
    // No listener. The join goes through the normal signed challenge over channels.
    HostedServer::start(
        0,
        FOLDER.into(),
        SEED,
        0,
        RemoteTransport::WebSocket { port: 0 },
    )
    .unwrap()
}

fn newcomer(hs: &mut HostedServer) -> Joiner {
    let mut j = Joiner::join_signed(hs, 2, [0x59; 32]);
    settle(&mut j, hs);
    let seat = &hs.server.players[j.slot];
    assert!(seat.verified_pubkey.is_some() && seat.server_simulated);
    j
}

fn idle(hs: &mut HostedServer, j: &mut Joiner, ticks: usize) {
    for _ in 0..ticks {
        j.ack();
        hs.tick();
        j.take_in();
    }
}

// Drive the server body along the maker's lane using the movement on ClientInput.
fn walk(hs: &mut HostedServer, j: &mut Joiner, north: i32) {
    let target = feet((1, 1, north));
    for _ in 0..100 {
        let pos = hs.server.players[j.slot].player.pos;
        let dz = pos.z - target.z;
        if dz.abs() < 0.27 {
            break;
        }
        let mut input = j.input();
        (input.x, input.y, input.z) = (pos.x, pos.y, pos.z);
        input.move_forward = dz.signum();
        j.rc.send_input(&input).unwrap();
        hs.tick();
        j.take_in();
    }
    idle(hs, j, 4);
    let at = hs.server.players[j.slot].player.pos;
    assert!(
        at.distance(target) < 0.5,
        "walk ended at {at}, expected {target}"
    );
}

/// Withdraw the actual sample and the pick from the shared chest. Use the same
/// prediction and log the window sends. Check custody on both sides after Close.
fn collect(hs: &mut HostedServer, j: &mut Joiner) -> Inventory {
    use crate::container_window::{ContainerClick, SharedContainer, container_in_reach};
    use crate::remote_client::RequestOutcome;
    use crate::window::{ClickCtx, ClickResult, Station};

    let eye = hs.server.players[j.slot].player.eye_pos();
    let (x, y, z) = cell(STORE);
    assert!(container_in_reach(eye, [x, y, z]));
    let mut inv = Inventory::new();
    let mut armour = [None; 4];
    let mut off = None;
    let mut ui = crate::craft_ui::CraftingUi::new();
    ui.log_open_container([x, y, z], &inv, &armour, &off);
    for op in ui.take_ops(&inv, &armour, &off) {
        j.rc.send_window_op(op);
    }
    idle(hs, j, 1);
    let opened = std::mem::take(&mut j.rc.pending_outcomes)
        .into_iter()
        .find_map(|answer| match answer {
            RequestOutcome::ContainerOpened(packet) => Some(packet),
            _ => None,
        })
        .expect("the bothy store answered");
    j.rc.note_window_event(opened.window_event);
    let mut mirror = SharedContainer::from_opened(&opened, &j.registry).unwrap();
    let ctx = ClickCtx::new(false, Station::Player, eye, |_| block::AIR).with_shared(true);
    for slot in [5, 2] {
        let click = ContainerClick::Withdraw { slot, all: true };
        assert_eq!(
            ui.apply_container_click(
                &mut inv,
                &mut armour,
                &mut off,
                mirror.as_mut(),
                &click,
                &ctx
            )
            .result,
            ClickResult::Done
        );
    }
    ui.close_container(&mut inv, &mut armour, &mut off);
    for op in ui.take_ops(&inv, &armour, &off) {
        j.rc.send_window_op(op);
    }
    idle(hs, j, 2);
    for (slot, source) in [(0, 5), (1, 2)] {
        assert!(hs.server.world.chest_at(cell(STORE)).unwrap().slots[source].is_none());
        assert_eq!(
            inv.slot(slot),
            hs.server.players[j.slot].inventory.slot(slot)
        );
    }
    assert!(matches!(inv.slot(1).unwrap().item, Item::Tool(_)));
    inv
}

fn repair(hs: &mut HostedServer, j: &mut Joiner, inv: &mut Inventory, at: Cell, free: bool) {
    let target = cell(at);
    // Aim back along the gap from the board on the other side. The guest
    // reads only the host's delivered PlaceState, just before spending.
    let support = cell(if at == INSIDE { (0, 0, 8) } else { (0, 0, 5) });
    let mut seat = crate::player_slot::PlayerSlot::new(0, hs.server.players[j.slot].player.pos, 1.0);
    seat.inventory.set_slot(0, inv.slot(0).cloned());
    seat.hotbar_slot = 0;
    seat.target_block = Some([support.0, support.1, support.2]);
    seat.target_face = [0, 0, target.2 - support.2];
    let shown = crate::places_edge::placement_note(
        &j.world, &[seat], 0, crate::play_mode::PlayMode::Survival, Some(j.rc.remote_places())
    );
    assert_eq!(shown, Some(if free { "Expect to use no blocks" } else { "Expect to use one block" }));
    let decision = crate::places_client::free_placement(
        j.rc.remote_places(),
        j.world.pace,
        false,
        inv.hotbar_placeable_id(0),
        target,
    );
    let (placed, claim) =
        crate::places_client::decide_then_take(decision, || inv.take_placeable_from_hotbar(0));
    assert_eq!((placed, claim), (Some(block::COBBLESTONE), free));
    let mut input = j.input();
    let (kind, id) = crate::inventory::item_to_ref(&Item::Block(block::COBBLESTONE)).to_wire();
    input.hotbar_slot = Some(0);
    (input.held_kind, input.held_id) = (kind, id);
    input
        .edit_hands
        .push((protocol::EDIT_HAND_PLACEMENT, kind, id, Hand::Main));
    input.edit_free.push(claim);
    input.block_changes.push(edit(target, placed.unwrap()));
    j.rc.send_input(&input).unwrap();
    hs.tick();
    j.take_in();
    assert_eq!(read(&hs.server.world, at), block::COBBLESTONE);
    assert_eq!(inv.slot(0), hs.server.players[j.slot].inventory.slot(0));
}

fn lift(hs: &mut HostedServer, j: &mut Joiner, inv: &mut Inventory, at: Cell, expected: u8) {
    let (x, y, z) = cell(at);
    let before = cobble(&hs.server.players[j.slot].inventory);
    assert_eq!(cobble(inv), before);
    let item = &hs.server.players[j.slot].inventory.slot(1).unwrap().item;
    let (kind, id) = crate::inventory::item_to_ref(item).to_wire();
    let mut input = j.input();
    input.hotbar_slot = Some(1);
    (input.held_kind, input.held_id) = (kind, id);
    input.edit_hands.push((1, kind, id, Hand::Main));
    input.mined.push(protocol::MinedBlock {
        x,
        y,
        z,
        tool: crate::inventory::item_to_wire_full(item),
    });
    input.block_changes.push(edit((x, y, z), block::AIR));
    j.rc.send_input(&input).unwrap();
    hs.tick();
    j.take_in();
    assert_eq!(read(&hs.server.world, at), block::AIR);
    assert!(!hs.server.world.is_free_cell(x, y, z));
    // A drop is credited to the server's copy only after the client receives
    // and acknowledges its numbered grant. A free tile must send no grant.
    let grants = std::mem::take(&mut j.rc.pending_grants);
    assert_eq!(grants.len(), usize::from(expected - before));
    for grant in grants {
        assert_eq!(grant.count, 1);
        assert_eq!(
            (grant.item_kind, grant.item_id),
            crate::inventory::item_to_ref(&Item::Block(block::COBBLESTONE)).to_wire()
        );
        assert!(inv.add_block(block::COBBLESTONE));
        j.rc.note_window_event(grant.window_event);
    }
    idle(hs, j, 2);
    assert!(j.rc.pending_grants.is_empty());
    assert_eq!(cobble(inv), expected);
    assert_eq!(cobble(&hs.server.players[j.slot].inventory), expected);
}

#[test]
fn an_empty_crossing_waits_then_a_signed_guest_can_build_across_the_edge_and_return() {
    let _root = save::WorldsRootGuard::new("millrace-return-guest");
    drop(prepare());
    let mut hs = dedicated();
    let before = hs.server.world.places.places[&TOWN].clone();
    let now = hs.server.tick_counter;
    let lived = hs.server.world.places.lived_ticks;
    for _ in 0..40 {
        hs.tick();
    }
    assert_eq!(hs.server.tick_counter, now + 40);
    assert_eq!(hs.server.world.places.lived_ticks, lived);
    let p = &hs.server.world.places.places[&TOWN];
    assert_eq!((p.life, p.rungs), (before.life, before.rungs));
    assert_eq!(p.stage(), Stage::Camp);
    let mut j = newcomer(&mut hs);
    walk(&mut hs, &mut j, 2);
    let mut inv = collect(&mut hs, &mut j);
    let count = cobble(&inv);
    assert!(hs.server.world.places.lived_ticks > lived);
    assert_eq!(hs.server.world.places.places[&TOWN].rungs, before.rungs);

    walk(&mut hs, &mut j, 8);
    idle(&mut hs, &mut j, 40);
    assert_town(&hs.server.world, hs.server.tick_counter);
    let view = j.rc.remote_places().view(TOWN).unwrap().1;
    assert_eq!(view.stage, Stage::Town as u8);
    assert!(!view.you_are_member);
    for at in [INSIDE, OUTSIDE] {
        let (x, _, z) = cell(at);
        let w = &hs.server.world;
        assert_eq!(
            crate::places_client::boons_at(j.rc.remote_places(), j.world.pace, false, x, z),
            boons_at(&w.places, w.pace, x, z)
        );
    }
    let damage = edit(cell(BOARD), block::AIR);
    assert_eq!(
        hs.validate_block_edit(j.slot, &damage, protocol::ItemRef::Empty.to_wire(), 0),
        Err(EditRefusal::SomeoneElsesBuild)
    );
    wire(&mut j, &mut hs, damage);
    assert_eq!(read(&hs.server.world, BOARD), block::OAK_PLANKS);

    // Stand on the opposite side both times. The target cell decides the price.
    walk(&mut hs, &mut j, 5);
    repair(&mut hs, &mut j, &mut inv, INSIDE, true);
    assert_eq!(cobble(&inv), count);
    walk(&mut hs, &mut j, 8);
    repair(&mut hs, &mut j, &mut inv, OUTSIDE, false);
    assert_eq!(cobble(&inv), count - 1);
    let author = hs.joiner_author_key(j.slot).unwrap();
    assert_repairs(&hs.server.world, &author);
    hs.server.try_save().unwrap();
    drop(j);
    drop(hs);

    let mut hs = dedicated();
    assert_repairs(&hs.server.world, &author);
    let mut j = newcomer(&mut hs);
    assert_eq!(hs.joiner_author_key(j.slot).as_ref(), Some(&author));
    assert_eq!(cobble(&hs.server.players[j.slot].inventory), count - 1);
    walk(&mut hs, &mut j, 8);
    lift(&mut hs, &mut j, &mut inv, INSIDE, count - 1);
    lift(&mut hs, &mut j, &mut inv, OUTSIDE, count);
    assert_stock(&hs.server.world, hs.server.tick_counter);
}

fn playtest_archive() -> Vec<u8> {
    let h = prepare();
    let meta = save::load_world_meta(FOLDER);
    let data = std::fs::read(save::world_dir(FOLDER).join("world.dat")).unwrap();
    let saved = save::read_world_save(&data).unwrap();
    let bytes = world_archive::pack_world_for_export(&meta, saved, h.world(), &[]).unwrap();
    let mut w = World::new();
    let (imported, saved, images) = world_archive::unpack_world_for_import(&bytes, &mut w).unwrap();
    assert!(images.is_empty() && saved.block_authors.is_none());
    assert!(imported.pop_secret.is_some() && imported.pop_secret != meta.pop_secret);
    w.apply_meta_rules(&imported);
    save::apply_world_save_state(&mut w, &saved);
    let p = &w.places.places[&TOWN];
    assert!(p.founder.is_none() && p.members.is_empty());
    assert_eq!(p.stage(), Stage::Camp);
    assert_eq!(p.rungs[STONE].progress, FULL - 1);
    assert_stock(&w, saved.clock().unwrap().tick_counter);
    assert_eq!(read(&w, BOARD), block::OAK_PLANKS);
    assert_eq!(read(&w, INSIDE), block::AIR);
    assert_eq!(read(&w, OUTSIDE), block::AIR);
    assert!(w.chest_at(cell(STORE)).unwrap().slots[5].is_some());
    bytes
}

#[test]
fn sharing_the_crossing_preserves_the_work_and_forgets_the_maker() {
    let _root = save::WorldsRootGuard::new("millrace-return-share");
    playtest_archive();
}

#[test]
#[ignore = "writes a new .axeworld at AXENSTAX_MILLRACE_RETURN for a manual playtest"]
fn export_millrace_return_for_playtesting() {
    use std::io::Write;
    let _root = save::WorldsRootGuard::new("millrace-return-export");
    let path = std::path::PathBuf::from(std::env::var_os("AXENSTAX_MILLRACE_RETURN").unwrap());
    assert!(path.is_absolute() && path.extension().is_some_and(|ext| ext == "axeworld"));
    let bytes = playtest_archive();
    let mut file = std::fs::File::create_new(path).unwrap();
    file.write_all(&bytes).unwrap();
}
