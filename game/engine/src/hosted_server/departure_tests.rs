//! Real signed attachment, inbound Disconnect, world publication and return.
//! The paid blocks are either in the chest or in this player's bag. The
//! private Plan keeps its marker even when its old seat has another occupant.
use super::{HostedServer, c3d_tests::hear, gate_join, tests};
use crate::{
    block,
    handover::live::eligibility,
    item::{Item, ItemStack},
    joiner_stage::{CUT, Cut},
    plan::{PlanData, marker},
    protocol::{PacketType, serialize_packet},
    save::WorldsRootGuard,
    transport::{ChannelClientTransport, ClientTransport as _},
    window_events::effective_window,
};
use std::fs;

const FIRST: [u8; 32] = [66; 32];
const OTHER: [u8; 32] = [39; 32];
const CHEST: (i32, i32, i32) = (1, 82, 1);
const STOCK: u8 = 11;
const MARK: [u8; 32] = [23; 32];

fn join(hs: &mut HostedServer, identity: [u8; 32], binding: u8) -> (usize, ChannelClientTransport) {
    let binding = Some([binding; 32]);
    let client = hs.attach_test_remote_with_binding(binding);
    tests::send_signed_join(&client, identity, binding);
    hs.tick();
    let accept = tests::join_installed(hs, &client, HostedServer::tick);
    (accept.player_index as usize, client)
}

fn leave(hs: &mut HostedServer, slot: usize, client: ChannelClientTransport) {
    client.send_to_server(&serialize_packet(PacketType::Disconnect, &()));
    hs.tick();
    assert!(hs.slot_is_free(slot));
    assert!(hs.server.departures.pending());
}

fn fixture(name: &str) -> (HostedServer, usize, ChannelClientTransport) {
    let mut hs = tests::start_room_test_server(name, 0);
    let (i, client) = join(&mut hs, FIRST, 17);
    let mut chest = crate::chest::ChestData::default();
    chest.slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, STOCK));
    hs.server.world.set_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
    hs.server.world.insert_chest(CHEST, chest);
    hs.server.players[i].inventory.set_slot(
        7,
        Some(ItemStack {
            item: Item::Plan(Box::new(PlanData::marker_placeholder(MARK, true))),
            count: 1,
        }),
    );
    hs.server.try_save().expect("the manual baseline");
    assert_stock(&hs, i, 0);
    (hs, i, client)
}

fn take_stock(hs: &mut HostedServer, i: usize) {
    let paid = hs.server.world.chest_at_mut(CHEST).unwrap().slots[0].take().unwrap();
    assert!(hs.server.players[i].inventory.add_item(paid).is_none());
    let bag = &mut hs.server.players[i].inventory;
    let plan = bag.slot(7).cloned().unwrap();
    bag.set_slot(7, None);
    bag.set_slot(8, Some(plan));
    assert_stock(hs, i, STOCK);
}

fn assert_stock(hs: &HostedServer, i: usize, carried: u8) {
    let chest = hs.server.world.chest_at(CHEST).unwrap();
    let window = effective_window(&hs.server.players[i]);
    let at = if carried == 0 { 7 } else { 8 };
    assert!(matches!(&window.inv.slot(at).unwrap().item, Item::Plan(data) if marker(data) == MARK));
    let bag = window
        .inv
        .slots_iter()
        .flatten()
        .chain(window.offhand.iter())
        .chain(window.cursor.iter())
        .chain(window.grid.iter().flatten().flatten());
    let mut plans = 0;
    let mut paid = 0;
    for stack in bag {
        match &stack.item {
            Item::Block(block::OAK_PLANKS) => paid += stack.count,
            Item::Plan(data) => {
                assert_eq!(marker(data), MARK);
                plans += stack.count;
            }
            _ => {}
        }
    }
    let in_chest = chest
        .slots
        .iter()
        .flatten()
        .filter(|stack| stack.item == Item::Block(block::OAK_PLANKS))
        .map(|stack| stack.count)
        .sum::<u8>();
    assert_eq!((paid, plans, in_chest + paid), (carried, 1, STOCK));
}

#[test]
fn disconnect_and_crash_restore_one_copy_of_the_planks_and_the_marked_plan() {
    for cut in [None, Some(Cut::BeforeCommit), Some(Cut::AfterCommit)] {
        let _root = WorldsRootGuard::new("departure-crash");
        let (mut hs, i, client) = fixture("crash");
        let path = hs.server.joiner_path(hs.server.players[i].verified_pubkey.unwrap());
        let baseline = fs::read(&path).unwrap();
        take_stock(&mut hs, i);
        leave(&mut hs, i, client);
        assert_eq!(fs::read(&path).unwrap(), baseline, "no lone leave write");
        assert!(matches!(
            hs.server.checkpoint(),
            Err(crate::authority_checkpoint::CheckpointError::Unrestorable(why)) if why.contains("departed players")
        ));
        if let Some(step) = cut {
            CUT.set(Some(step));
            let result = hs.server.try_save();
            CUT.set(None);
            assert!(result.unwrap_err().contains("cut short"));
            assert!(hs.server.departures.pending());
        }
        drop(hs);
        let mut back = tests::start_room_test_server("crash", 0);
        let (slot, _client) = join(&mut back, FIRST, 18);
        assert_stock(&back, slot, if cut == Some(Cut::AfterCommit) { STOCK } else { 0 });
    }
}

#[test]
fn failed_save_reused_seat_and_refused_return_keep_the_verified_players_record() {
    let _root = WorldsRootGuard::new("departure-return");
    let (mut hs, i, client) = fixture("retry");
    take_stock(&mut hs, i);
    leave(&mut hs, i, client);
    let (j, _other) = join(&mut hs, OTHER, 19);
    assert_eq!(j, i);
    let sp = &hs.server.players[j];
    assert!(effective_window(sp).inv.slots_iter().flatten().next().is_none());
    let seat = eligibility::Seat {
        slot: j,
        generation: sp.attach_gen,
        key: sp.verified_pubkey.unwrap(),
    };
    assert!(
        eligibility::seats(&hs.server, seat)
            .unwrap_err()
            .0
            .contains("players who left")
    );
    CUT.set(Some(Cut::BeforeCommit));
    let refused = hs.server.try_save();
    CUT.set(None);
    assert!(refused.unwrap_err().contains("cut short"));
    gate_join::REFUSE_BEFORE_ACCEPT.set(true);
    let denied = hs.attach_test_remote_with_binding(Some([20; 32]));
    tests::send_signed_join(&denied, FIRST, Some([20; 32]));
    hs.tick();
    assert_eq!(hear(&denied).rejects.len(), 1);
    assert!(hs.server.departures.pending(), "a late refusal cannot take the record");
    let (returning, client) = join(&mut hs, FIRST, 21);
    assert_ne!(returning, i);
    assert!(!hs.server.departures.pending());
    assert_stock(&hs, returning, STOCK);
    leave(&mut hs, returning, client);
    hs.shutdown();
    hs.server.try_save().expect("retry with both records");
    assert!(!hs.server.departures.pending());
    let records = eligibility::saved_record_keys(&crate::save::world_dir(&hs.server.world_name)).unwrap();
    assert_eq!(records.len(), 2);
    assert!(
        eligibility::saved_records(&records, [0; 32], seat.key).is_err(),
        "an offline third player needs consent"
    );
    drop(hs);
    let mut back = tests::start_room_test_server("retry", 0);
    let (slot, _client) = join(&mut back, FIRST, 22);
    assert_stock(&back, slot, STOCK);
}

#[test]
fn a_temporary_record_read_failure_does_not_poison_a_captured_departure() {
    let _root = WorldsRootGuard::new("departure-record-read");
    let (mut hs, i, client) = fixture("record-read");
    let pk = hs.server.players[i].verified_pubkey.unwrap();
    let path = hs.server.joiner_path(pk);
    let (j, _other) = join(&mut hs, OTHER, 25);
    hs.server.try_save().unwrap();
    let foreign = fs::read(hs.server.joiner_path(hs.server.players[j].verified_pubkey.unwrap())).unwrap();
    let safe = path.with_extension("aside");
    let baseline = fs::read(&path).unwrap();
    take_stock(&mut hs, i);
    leave(&mut hs, i, client);

    let refused = |hs: &mut HostedServer, binding: u8| {
        let binding = Some([binding; 32]);
        let denied = hs.attach_test_remote_with_binding(binding);
        tests::send_signed_join(&denied, FIRST, binding);
        hs.tick();
        assert_eq!(hear(&denied).rejects.len(), 1);
        assert!(hs.server.departures.waiting(pk));
        assert!(hs.server.try_save().is_err(), "never overwrite a refused record");
        assert!(hs.server.departures.waiting(pk));
    };

    // The first read fails even as root. Put the exact bytes back and let
    // the player rejoin before any further save. Their newer bag must win.
    fs::rename(&path, &safe).unwrap();
    fs::create_dir(&path).unwrap();
    refused(&mut hs, 26);
    fs::remove_dir(&path).unwrap();
    fs::rename(&safe, &path).unwrap();
    let (slot, client) = join(&mut hs, FIRST, 27);
    assert_stock(&hs, slot, STOCK);
    assert!(!hs.server.departures.waiting(pk));
    leave(&mut hs, slot, client);

    // A perfectly readable record for another player is not authority.
    fs::write(&path, &foreign).unwrap();
    refused(&mut hs, 30);
    assert_eq!(fs::read(&path).unwrap(), foreign);

    // A damaged record must also stop a save. After repair the host can
    // save without asking the departed player to reconnect first.
    fs::write(&path, &baseline[..4]).unwrap();
    refused(&mut hs, 28);
    assert_eq!(fs::read(&path).unwrap(), &baseline[..4]);
    fs::write(&path, &baseline).unwrap();
    hs.server.try_save().expect("retry after the original record is readable again");
    assert!(!hs.server.departures.pending());
    drop(hs);
    let mut back = tests::start_room_test_server("record-read", 0);
    let (slot, _client) = join(&mut back, FIRST, 29);
    assert_stock(&back, slot, STOCK);
}

#[test]
fn a_failed_initial_read_cannot_admit_a_blank_player_or_block_the_host_save() {
    let _root = WorldsRootGuard::new("departure-first-read");
    let (mut hs, i, client) = fixture("first-read");
    let pk = hs.server.players[i].verified_pubkey.unwrap();
    let path = hs.server.joiner_path(pk);
    leave(&mut hs, i, client);
    hs.server.try_save().unwrap();
    drop(hs);
    let mut hs = tests::start_room_test_server("first-read", 0);
    let baseline = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    for attempt in [31, 32] {
        let binding = Some([attempt; 32]);
        let client = hs.attach_test_remote_with_binding(binding);
        tests::send_signed_join(&client, FIRST, binding);
        hs.tick();
        let heard = hear(&client);
        assert!(heard.accepts.is_empty());
        assert_eq!(heard.rejects.len(), 1);
        assert!(hs.server.failed_joiner_reads.contains(&pk));
        assert!(!hs.server.departures.pending());
        if attempt == 31 {
            fs::remove_dir(&path).unwrap();
            fs::write(&path, &baseline).unwrap();
        }
    }
    hs.server.try_save().expect("the refused seat cannot hold up other players");
    assert_eq!(fs::read(&path).unwrap(), baseline);
    drop(hs);
    let mut back = tests::start_room_test_server("first-read", 0);
    let (slot, _client) = join(&mut back, FIRST, 33);
    assert_stock(&back, slot, 0);
}

#[test]
fn a_refused_departure_capture_holds_its_original_seat_until_repaired() {
    let _root = WorldsRootGuard::new("departure-held");
    let (mut hs, i, client) = fixture("held");
    take_stock(&mut hs, i);
    let personal = hs.server.players[i].personal.as_mut().unwrap();
    let valid = std::mem::take(&mut personal.bytes);
    leave(&mut hs, i, client);
    assert!(hs.server.departures.holds_slot(i));
    assert!(hs.server.try_save().unwrap_err().contains("seat is held"));
    let (j, _other) = join(&mut hs, OTHER, 23);
    assert_ne!(i, j);
    let denied = hs.attach_test_remote_with_binding(Some([24; 32]));
    tests::send_signed_join(&denied, FIRST, Some([24; 32]));
    hs.tick();
    assert_eq!(hear(&denied).rejects.len(), 1);
    hs.server.players[i].personal.as_mut().unwrap().bytes = valid;
    let (slot, _client) = join(&mut hs, FIRST, 25);
    assert!(!hs.server.departures.holds_slot(i));
    assert_stock(&hs, slot, STOCK);
    hs.server.try_save().unwrap();
}
