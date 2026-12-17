//! Carrier narrow fix (notes 19 and 20a): the quest twins of
//! `pack_tests/carrier.rs`, through the real quest fixture (its client
//! applies every packet through the production functions and the install
//! decision `pack_client::installs_canonical`).
use super::quest_live_fixture::Rig;
use crate::{
    action_identity::{ActionFate, InventoryMode},
    block,
    item::{Item, ItemStack, MaterialId},
    quest_wire::{QuestNote, QuestOperation},
};

fn bread(n: u8) -> ItemStack {
    ItemStack { item: Item::Material(MaterialId::Bread), count: n }
}
fn count(inv: &crate::inventory::Inventory, item: &Item) -> u32 {
    inv.slots_iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum()
}
fn floor(rig: &Rig, item: &Item) -> u32 {
    rig.host.server.ecs.query::<&crate::entity::ItemEntity>().iter()
        .filter(|(_, drop)| &drop.stack.item == item)
        .map(|(_, drop)| u32::from(drop.stack.count)).sum()
}
fn set_both(rig: &mut Rig, at: usize, stack: Option<ItemStack>) {
    rig.host.server.players[rig.i].inventory.set_slot(at, stack.clone());
    rig.actor.inventory.set_slot(at, stack);
}

#[test]
fn quest_mirror_refused_keeps_client_only_items() {
    let mut rig = Rig::new("carrier-20a", InventoryMode::Mirror, true);
    for at in 0..36 { set_both(&mut rig, at, None); }
    rig.host.server.players[rig.i].inventory.set_slot(20, Some(ItemStack::new_block(block::DIRT, 20)));
    rig.actor.inventory.set_slot(21, Some(bread(21)));
    let reply = rig.request(0, QuestOperation::Talk);
    assert_eq!((reply.result.fate, reply.result.note), (ActionFate::Refused, QuestNote::Updated));
    assert_eq!(rig.actor.inventory.slot(21), Some(&bread(21)), "the client keeps its own bread");
    assert_eq!(rig.actor.inventory.slot(20), None, "the host's dirt never appears on the client");
    let shadow = &rig.host.server.players[rig.i].inventory;
    assert_eq!(shadow.slot(20), Some(&ItemStack::new_block(block::DIRT, 20)));
    assert_eq!(shadow.slot(21), None);
    for at in (0..36).filter(|at| *at != 20 && *at != 21) {
        assert_eq!(rig.actor.inventory.slot(at), None, "unrelated client slot {at}");
        assert_eq!(shadow.slot(at), None, "unrelated host slot {at}");
    }
}

/// Control: matching windows reach the real quest rule.
#[test]
fn quest_matching_window_control_is_accepted() {
    let mut rig = Rig::new("carrier-match", InventoryMode::Mirror, true);
    for at in 0..36 { set_both(&mut rig, at, None); }
    let reply = rig.request(0, QuestOperation::Talk);
    assert_eq!(reply.result.fate, ActionFate::Accepted);
}

/// Note 19, quest twin: the client is full (one dirt moved into slot 0, a
/// change only it knows), the host's copy has slot 0 free. One stone is
/// granted after the press is built and before it is served; the refused
/// quest's deferred unfit report then returns exactly one stone.
#[test]
fn quest_mirror_drifted_unfit_grant_then_refused_is_one_stone() {
    let mut rig = Rig::new("carrier-19", InventoryMode::Mirror, true);
    for at in 0..36 { set_both(&mut rig, at, Some(ItemStack::new_block(block::DIRT, 64))); }
    rig.host.server.players[rig.i].inventory.set_slot(0, None);
    rig.actor.inventory.set_slot(0, Some(ItemStack::new_block(block::DIRT, 1)));
    rig.actor.inventory.set_slot(1, Some(ItemStack::new_block(block::DIRT, 63)));
    let packet = rig.packet(0, QuestOperation::Talk);
    rig.grant_unheard(vec![ItemStack::new_block(block::STONE, 1)]);
    let reply = rig.send(&packet);
    assert_eq!(reply.before.len(), 1, "the grant is heard before the result");
    rig.apply(&reply);
    assert_eq!((reply.result.fate, reply.result.note), (ActionFate::Refused, QuestNote::Updated));
    let stone = Item::Block(block::STONE);
    let shadow = count(&rig.host.server.players[rig.i].inventory, &stone);
    assert_eq!((count(&rig.actor.inventory, &stone), shadow, floor(&rig, &stone)), (0, 0, 1), "(client, host copy, floor)");
    assert_eq!(count(&rig.actor.inventory, &Item::Block(block::DIRT)), 35 * 64, "the client's own dirt is untouched");
}

/// Independent diff review minor: the quest twin of the accepted prefix with
/// deferred feedback. Windows agree when the Talk is built; then the client
/// fills slot 0 (a change only it knows) and one stone is granted before the
/// Talk is served. The client cannot fit the grant and reports it unfit after
/// the result; the accepted install already brought the stone, so the report
/// returns nothing landed: one stone, in the bag on both copies.
#[test]
fn quest_mirror_drifted_unfit_grant_then_accepted_is_one_stone() {
    let mut rig = Rig::new("carrier-19-accepted", InventoryMode::Mirror, true);
    for at in 0..36 { set_both(&mut rig, at, Some(ItemStack::new_block(block::DIRT, 64))); }
    set_both(&mut rig, 0, None);
    let packet = rig.packet(0, QuestOperation::Talk);
    rig.actor.inventory.set_slot(0, Some(ItemStack::new_block(block::DIRT, 1)));
    rig.actor.inventory.set_slot(1, Some(ItemStack::new_block(block::DIRT, 63)));
    rig.grant_unheard(vec![ItemStack::new_block(block::STONE, 1)]);
    let reply = rig.send(&packet);
    assert_eq!(reply.before.len(), 1, "the grant is heard before the result");
    rig.apply(&reply);
    assert_eq!(reply.result.fate, ActionFate::Accepted);
    let stone = Item::Block(block::STONE);
    let shadow = count(&rig.host.server.players[rig.i].inventory, &stone);
    assert_eq!((count(&rig.actor.inventory, &stone), shadow, floor(&rig, &stone)), (1, 1, 0), "(client, host copy, floor)");
}
