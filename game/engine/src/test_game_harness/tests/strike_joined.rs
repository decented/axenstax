//! Tier 3 S2 step B1 (review) — the hand strike through the PRODUCTION joined client: a real
//! `GameState` (the arms in `game_loop`, `send_strike`, `RemoteClient`) joined to a real
//! dedicated `HostedServer`, driven by the real Use press. The library tests
//! (`test_integration/hand_strike.rs`, `hosted_server/strike_tests.rs`) build the request
//! themselves; these would catch a regression in the client route (a hand defaulting to Main,
//! a Strict seat sending a legacy action).
use super::*;
use crate::action_identity::InventoryMode;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack, MaterialId};

fn flint_stack() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron))
}

fn firestarter_stack() -> ItemStack {
    ItemStack::new_material(MaterialId::MagnesiumFirestarter, 1)
}

fn pickaxe_stack() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))
}

fn flint_durability(stack: Option<&ItemStack>) -> Option<u16> {
    match stack.map(|s| &s.item) {
        Some(Item::Tool(t)) if t.tool_type == ToolType::FlintAndSteel => Some(t.durability),
        _ => None,
    }
}

/// One Use press through the real input: a press, a frame, the release.
fn use_press(hg: &mut HeadlessGame) {
    hg.state.players[0].place_cooldown = 0;
    hg.state.input.cursor_captured = true;
    hg.state.input.mouse_button_pressed(winit::event::MouseButton::Right);
    hg.frames(1);
    hg.state.input.mouse_button_released(winit::event::MouseButton::Right);
    hg.frames(1);
}

fn aim_block(hg: &mut HeadlessGame, cell: [i32; 3]) {
    aim_at(hg, glam::Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5));
}

/// `stack` in the chosen hand and `other` in the other, on the client and on the server's copy of
/// the joiner's window (the same window on both sides).
fn hold(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, slot: usize, hand: crate::hands::Hand, stack: ItemStack) {
    let (main, off) = match hand {
        crate::hands::Hand::Main => (stack, pickaxe_stack()),
        crate::hands::Hand::Off => (pickaxe_stack(), stack),
    };
    let p = &mut hg.state.players[0];
    p.hotbar_slot = 0;
    p.inventory.set_slot(0, Some(main.clone()));
    p.offhand = Some(off.clone());
    let sp = &mut server.server.players[slot];
    sp.hotbar_slot = 0;
    sp.inventory.set_slot(0, Some(main));
    sp.offhand = Some(off);
}

/// A keg and a plank two blocks ahead of the joiner, in the client's world and the server's.
fn place_targets(hg: &mut HeadlessGame, server: &mut crate::hosted_server::HostedServer, feet: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    let (keg, plank) = ([feet[0], feet[1], feet[2] - 2], [feet[0] + 2, feet[1], feet[2] - 2]);
    for (cell, b) in [(keg, block::BLASTING_KEG), (plank, block::OAK_PLANKS)] {
        hg.state.world.set_block(cell[0], cell[1], cell[2], b);
        server.server.world.set_block(cell[0], cell[1], cell[2], b);
    }
    (keg, plank)
}

fn keg_fuse(server: &crate::hosted_server::HostedServer, cell: [i32; 3]) -> u32 {
    server.server.world.power_device_at((cell[0], cell[1], cell[2])).map_or(0, |d| d.charge)
}

/// A Mirror joiner with flint and steel in the OFF-hand and a pickaxe in the main hand lights a
/// keg and burns a plank through the real Use press: the request names the off-hand, the server
/// serves it, the flint wears there on both copies of the window and the pickaxe is untouched. The
/// Firestarter from the off-hand the same, and never wears.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_mirror_joiner_strikes_from_the_off_hand_through_the_real_client() {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode("strike-mirror", InventoryMode::Mirror);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let fresh = flint_durability(Some(&flint_stack())).expect("a flint and steel");
    let (keg, plank) = place_targets(&mut hg, &mut server, feet);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(!hg.state.strict_window_connection(), "a Mirror seat");

    // Flint and steel, off-hand, at the keg.
    hold(&mut hg, &mut server, slot, crate::hands::Hand::Off, flint_stack());
    aim_block(&mut hg, keg);
    use_press(&mut hg);
    settle(&mut server, &mut hg);
    assert!(keg_fuse(&server, keg) > 0, "the keg's fuse burns on the authority");
    assert_eq!(flint_durability(hg.state.players[0].offhand.as_ref()), Some(fresh - 1), "the client's off-hand flint wore");
    assert_eq!(flint_durability(server.server.players[slot].offhand.as_ref()), Some(fresh - 1), "and the server's copy of it");
    assert_eq!(hg.state.players[0].inventory.slot(0), Some(&pickaxe_stack()), "the main hand's pickaxe is untouched");

    // The Firestarter, off-hand, at the plank: it burns, nothing wears.
    hold(&mut hg, &mut server, slot, crate::hands::Hand::Off, firestarter_stack());
    aim_block(&mut hg, plank);
    use_press(&mut hg);
    settle(&mut server, &mut hg);
    assert_eq!(server.server.world.get_block(plank[0], plank[1], plank[2]), block::FIRE, "the plank burns on the authority");
    assert_eq!(hg.state.players[0].offhand, Some(firestarter_stack()), "the Firestarter is kept whole");
    assert!(server.server.fire.active() >= 1, "the authority's fire system holds the flame");
    assert!(hg.state.joined() && hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_connected()), "no disconnect");
}

/// A Strict joiner with a lighter in the main hand, then in the off-hand, flint and steel then the
/// Firestarter, uses a keg and a plank: nothing is sent (no request recorded, no typed action
/// reserved), nothing is predicted, nothing is worn, nothing is lit and the session is not closed.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_strict_joiner_strikes_nothing_through_the_real_client() {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode("strike-strict", InventoryMode::Strict);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let fresh = flint_durability(Some(&flint_stack())).expect("a flint and steel");
    let (keg, plank) = place_targets(&mut hg, &mut server, feet);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.strict_window_connection(), "a Strict seat");
    for hand in [crate::hands::Hand::Main, crate::hands::Hand::Off] {
        for lighter in [flint_stack(), firestarter_stack()] {
            hold(&mut hg, &mut server, slot, hand, lighter.clone());
            for cell in [keg, plank] {
                aim_block(&mut hg, cell);
                use_press(&mut hg);
                for _ in 0..4 {
                    harness_step(&mut server, &mut hg);
                }
                let why = format!("{hand:?} {:?} at {cell:?}", lighter.item);
                assert_eq!(hg.state.joiner_actions.len(), 0, "{why}: no request recorded");
                let rc = hg.state.remote_client.as_ref().expect("joined");
                assert_eq!(rc.action_journal.as_ref().map(|j| j.len()), Some(0), "{why}: no typed action reserved");
                assert_eq!(keg_fuse(&server, keg), 0, "{why}: no fuse");
                assert_eq!(server.server.fire.active(), 0, "{why}: nothing lit");
                assert_eq!(server.server.world.get_block(plank[0], plank[1], plank[2]), block::OAK_PLANKS, "{why}: the plank stands on the authority");
                assert_eq!(hg.state.world.get_block(plank[0], plank[1], plank[2]), block::OAK_PLANKS, "{why}: and nothing was predicted");
                assert_eq!(hg.state.world.get_block(keg[0], keg[1], keg[2]), block::BLASTING_KEG, "{why}: the keg stands");
                let (client, copy) = match hand {
                    crate::hands::Hand::Main => (hg.state.players[0].inventory.slot(0), server.server.players[slot].inventory.slot(0)),
                    crate::hands::Hand::Off => (hg.state.players[0].offhand.as_ref(), server.server.players[slot].offhand.as_ref()),
                };
                if flint_durability(Some(&lighter)).is_some() {
                    assert_eq!((flint_durability(client), flint_durability(copy)), (Some(fresh), Some(fresh)), "{why}: no wear");
                }
                assert!(hg.state.joined() && hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_connected()), "{why}: no disconnect");
            }
        }
    }
}

/// Tier 3 S2 (B2 review) — a joined client simulates no fire. It holds no author table, so its own
/// spread would burn planks a place spares on the authority; every FIRE block it shows arrives as an
/// ordinary block change. A flame is streamed beside the founder's authored planks (on three sides)
/// and nobody's planks (on the fourth): after enough ticks for several spread events the client's
/// authored planks are still planks, as the server's, and the fire the server let spread reached the
/// client (the unauthored planks are gone on both).
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_client_runs_no_fire_of_its_own() {
    use crate::authorship::AuthorKey;
    isolate_saves();
    let (mut hg, mut server, _slot) = joined_window_client_mode("fire-joined", InventoryMode::Mirror);
    let feet = clear_pad(&mut hg, Some(&mut server));
    server.server.world.pace = 2;
    hg.state.world.pace = 2;
    let founder = AuthorKey::Local(0);
    crate::test_integration::places::place_hearth(&mut server.server.world, (feet[0] - 3, feet[1], feet[2] - 3), &founder).expect("a Place");
    let flame = [feet[0], feet[1], feet[2] - 3];
    let authored = [[flame[0] + 1, flame[1], flame[2]], [flame[0], flame[1] + 1, flame[2]], [flame[0], flame[1], flame[2] - 1]];
    let free = [flame[0] - 1, flame[1], flame[2]];
    for cell in authored {
        server.server.world.place_player_block_as(cell[0], cell[1], cell[2], block::OAK_PLANKS, Some(&founder));
        hg.state.world.set_block(cell[0], cell[1], cell[2], block::OAK_PLANKS);
    }
    server.server.world.set_block(free[0], free[1], free[2], block::OAK_PLANKS);
    hg.state.world.set_block(free[0], free[1], free[2], block::OAK_PLANKS);
    // The flame stands in both worlds, and the client's fire system knows it from the streamed column.
    let now = server.server.tick_counter;
    assert!(server.server.fire.ignite(&mut server.server.world, flame[0], flame[1], flame[2], now, None), "the server's flame");
    hg.state.world.set_block(flame[0], flame[1], flame[2], block::FIRE);
    let (cx, cz) = (flame[0].div_euclid(16), flame[2].div_euclid(16));
    hg.state.fire.register_column_fires(cx, cz, &hg.state.world, hg.state.tick_counter);
    for _ in 0..500 {
        harness_step(&mut server, &mut hg);
    }
    for cell in authored {
        let at = |w: &crate::world::World| w.get_block(cell[0], cell[1], cell[2]);
        assert_eq!(at(&server.server.world), block::OAK_PLANKS, "the server spares {cell:?}");
        assert_eq!(at(&hg.state.world), block::OAK_PLANKS, "and so does the client's screen: {cell:?}");
    }
    let at = |w: &crate::world::World, c: [i32; 3]| w.get_block(c[0], c[1], c[2]);
    assert_ne!(at(&server.server.world, free), block::OAK_PLANKS, "the fire the server lets spread burns nobody's planks");
    assert_eq!(at(&hg.state.world, free), at(&server.server.world, free), "and the client is told: it shows what the server holds");
    assert_eq!(at(&hg.state.world, flame), at(&server.server.world, flame), "the flame's own cell agrees too");
    assert!(hg.state.joined() && hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_connected()), "no disconnect");
}
