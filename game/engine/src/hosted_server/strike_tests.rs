//! Tier 3 S2 step B1 — a hand strike on a REAL `RemoteClient` joined to a real `HostedServer`:
//! the Strict half (a Strict seat sends nothing) and a Mirror joiner's fence gate (the click is
//! the gate's own toggle, whatever is in hand, and nothing burns). The Mirror strike itself, in
//! either hand, is `test_integration/hand_strike.rs`.
use super::c3d_client_edit_tests::{joined, CELLS};
use super::c3d_door_tests::mirror_joined;
use crate::block::{BLASTING_KEG, OAK_FENCE_GATE, OAK_PLANKS};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hands::Hand;
use crate::item::{Item, ItemStack, MaterialId};

fn flint() -> Item {
    Item::Tool(Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron))
}

fn pickaxe() -> Item {
    Item::Tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))
}

fn durability(cell: Option<&ItemStack>) -> Option<u16> {
    match cell.map(|s| &s.item) {
        Some(Item::Tool(t)) if t.tool_type == ToolType::FlintAndSteel => Some(t.durability),
        _ => None,
    }
}

/// A Strict seat's keg and flame click sends nothing, whichever hand holds the lighter and
/// whichever lighter it is: `strike_request` (what `GameState::send_strike` builds its request
/// with) answers no request, so no legacy `ItemAction` reaches the server (which would close the
/// session, `StrictTeardown::Untyped`), nothing is predicted, nothing is worn and nothing is
/// lit. A Mirror client builds the same request for the same claim.
#[test]
fn a_strict_seat_sends_no_strike_and_nothing_happens() {
    let mut j = joined("strike-strict", &[(0, ItemStack { item: pickaxe(), count: 1 })], true);
    let (keg, plank) = (CELLS[0], CELLS[1]);
    for (cell, b) in [(keg, BLASTING_KEG), (plank, OAK_PLANKS)] {
        j.hs.server.world.set_block(cell[0], cell[1], cell[2], b);
        j.world.set_block(cell[0], cell[1], cell[2], b);
    }
    let world_before = (j.world.get_block(keg[0], keg[1], keg[2]), j.world.get_block(plank[0], plank[1], plank[2]));
    let lighters = [flint(), Item::Material(MaterialId::MagnesiumFirestarter)];
    for hand in [Hand::Main, Hand::Off] {
        for lighter in &lighters {
            // The lighter in `hand`, on the client and on the server's copy of the window.
            let stack = ItemStack { item: lighter.clone(), count: 1 };
            match hand {
                Hand::Main => {
                    j.inv.set_slot(0, Some(stack.clone()));
                    j.hs.server.players[j.i].inventory.set_slot(0, Some(stack));
                }
                Hand::Off => {
                    j.offhand = Some(stack.clone());
                    j.hs.server.players[j.i].offhand = Some(stack);
                }
            }
            let held = match hand {
                Hand::Main => j.inv.slot(0),
                Hand::Off => j.offhand.as_ref(),
            }
            .map(|s| s.item.clone());
            let (kind, id) = crate::inventory::item_to_ref(held.as_ref().unwrap()).to_wire();
            let full = crate::inventory::item_to_wire_full(held.as_ref().unwrap());
            for cell in [keg, plank] {
                let claim = (0, held.clone(), kind, id, full.clone());
                assert!(
                    crate::hand_strike::strike_request(Some(&j.rc), claim.clone(), cell, hand).is_none(),
                    "a Strict seat builds no strike request ({hand:?}, {lighter:?})"
                );
                // The same claim on a Mirror client is a request: the only difference is the mode.
                assert!(crate::hand_strike::strike_request(None, claim, cell, hand).is_some());
            }
            assert_eq!(j.rc.action_journal.as_ref().map(|journal| journal.len()), Some(0), "no typed action reserved");
            j.assert_honest("a Strict seat's strike click");
            let sp = j.sp();
            assert_eq!(sp.strict_refusals.stale_world + sp.strict_refusals.other, 0, "nothing refused");
            if matches!(lighter, Item::Tool(_)) {
                let fresh = Some(Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron).durability);
                let (client, server) = match hand {
                    Hand::Main => (j.inv.slot(0), j.hs.server.players[j.i].inventory.slot(0)),
                    Hand::Off => (j.offhand.as_ref(), j.hs.server.players[j.i].offhand.as_ref()),
                };
                assert_eq!((durability(client), durability(server)), (fresh, fresh), "no wear ({hand:?})");
            }
            assert!(j.hs.server.fire.active() == 0, "nothing lit");
            assert_eq!(j.hs.server.world.power_device_at((keg[0], keg[1], keg[2])).map_or(0, |d| d.charge), 0, "no fuse");
        }
    }
    assert_eq!((j.hs.server.world.get_block(keg[0], keg[1], keg[2]), j.hs.server.world.get_block(plank[0], plank[1], plank[2])), world_before, "the server's world is as it was");
    assert_eq!((j.world.get_block(keg[0], keg[1], keg[2]), j.world.get_block(plank[0], plank[1], plank[2])), world_before, "and nothing was predicted");
    assert!(!j.hs.disconnected[j.i], "no disconnect");
}

/// A Mirror joiner clicking a wooden fence gate with flint and steel in hand: the click is the
/// gate's own toggle (as with any item), so the gate opens, nothing burns, nothing is worn.
#[test]
fn a_struck_wooden_fence_gate_opens_and_nothing_burns_for_a_mirror_joiner() {
    let mut m = mirror_joined("strike-gate");
    let gate = [41, 80, 40];
    for w in [&mut m.hs.server.world, &mut m.world] {
        w.set_block(gate[0], gate[1], gate[2], OAK_FENCE_GATE);
    }
    let i = m.rc.player_index().expect("joined") as usize;
    let fresh = ItemStack { item: flint(), count: 1 };
    m.hs.server.players[i].inventory.set_slot(0, Some(fresh.clone()));
    assert!(!m.open_on_server(gate));
    assert_eq!(m.toggle(gate), crate::action_identity::ActionFate::Accepted, "the gate's Use is served");
    assert!(m.open_on_server(gate) && m.open_on_client(gate), "the gate opens on both copies");
    assert_eq!(m.hs.server.world.get_block(gate[0], gate[1], gate[2]), OAK_FENCE_GATE, "and nothing burns");
    assert_eq!(m.hs.server.fire.active(), 0);
    assert_eq!(m.hs.server.players[i].inventory.slot(0), Some(&fresh), "the flint and steel is not worn");
}
