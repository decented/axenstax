//! The controller's menu through the real game: View opens it, the D-pad and A go where it says, and B comes back.
use super::window_pads::{framed, tap, walk_to};
use super::*;
use crate::pad_menu::PadMenu;
use gilrs::Button;
use glam::Vec3;

fn rig(world: &str) -> HeadlessGame {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(world);
    clear_pad(&mut hg, None);
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad.pad_for_test(0);
    hg.frames(3);
    hg
}

fn choose(hg: &mut HeadlessGame, pad: usize, words: &str) {
    tap(hg, pad, Button::Select);
    walk_to(hg, pad, words, |_| {});
    tap(hg, pad, Button::South);
}

/// Player one, with a controller alone: the Map moves with the left stick and closes with B, a command runs, the
/// Challenges open, and none of it opens the bag, jumps or drops anything.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_controller_opens_the_map_the_challenges_and_a_command() {
    let mut hg = rig("pad-menu");
    let at = hg.state.players[0].player.pos;

    tap(&mut hg, 0, Button::Select);
    assert_eq!(hg.state.players[0].pad_menu, Some(PadMenu::Main));
    tap(&mut hg, 0, Button::South);
    assert_eq!(hg.state.players[0].pad_menu, Some(PadMenu::Main), "nothing is framed yet");
    tap(&mut hg, 0, Button::East);
    assert!(hg.state.players[0].pad_menu.is_none() && !hg.state.players[0].crafting_ui.open);

    choose(&mut hg, 0, "Map");
    assert!(hg.state.map_screen.open && hg.state.players[0].pad_menu.is_none());
    let (centre, bpp) = (hg.state.map_screen.centre, hg.state.map_screen.bpp);
    hg.state.gamepad.axis_for_test(0, gilrs::Axis::LeftStickX, 1.0);
    hg.frames(5);
    hg.state.gamepad.axis_for_test(0, gilrs::Axis::LeftStickX, 0.0);
    hg.frames(1);
    assert!(hg.state.map_screen.centre.0 > centre.0, "the stick moves the map east");
    let slot = hg.state.players[0].hotbar_slot;
    tap(&mut hg, 0, Button::RightTrigger);
    assert!(hg.state.map_screen.bpp < bpp, "RB zooms in");
    assert_eq!(hg.state.players[0].hotbar_slot, slot, "and leaves the hotbar alone");
    let pins = hg.state.world.waypoints.len();
    walk_to(&mut hg, 0, "📍 Pin map centre", |_| {});
    tap(&mut hg, 0, Button::South);
    assert_eq!(hg.state.world.waypoints.len(), pins + 1);
    tap(&mut hg, 0, Button::East);
    assert!(!hg.state.map_screen.open && !hg.state.players[0].crafting_ui.open);

    choose(&mut hg, 0, "Challenges");
    assert!(hg.state.challenge_board_open);
    tap(&mut hg, 0, Button::DPadDown);
    assert_eq!(framed(&hg), ["Start"]);
    tap(&mut hg, 0, Button::East);
    assert!(!hg.state.challenge_board_open && !hg.state.players[0].crafting_ui.open);

    hg.state.is_commands_enabled = true;
    choose(&mut hg, 0, "Commands");
    assert_eq!(hg.state.players[0].pad_menu, Some(PadMenu::Commands));
    walk_to(&mut hg, 0, "Make it night", |_| {});
    tap(&mut hg, 0, Button::South);
    assert!(hg.state.players[0].pad_menu.is_none());
    assert!((19_000..19_100).contains(&hg.state.world_time), "{}", hg.state.world_time);

    // The last A chose a row: it must not be a jump now.
    let here = hg.state.players[0].player.pos;
    hg.frames(10);
    assert!((hg.state.players[0].player.pos - here).length() < 0.01 && (here - at).length() < 0.5);
}

/// Player two's own menu, beside player one's game: every item, the kinds on LB and RB, and one into the bag in
/// Creative. Player one's controller does nothing in it, and player one is offered none of it.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_player_two_finds_an_item_with_their_own_controller() {
    use crate::inventory_explorer::ExplorerCategory;
    let mut hg = rig("pad-items");
    hg.state.gamepad.pad_for_test(1);
    let beside = hg.state.players[0].player.pos + Vec3::new(2.0, 0.0, 0.0);
    assert_eq!(hg.state.add_local_seat(beside), 1);
    hg.state.is_creative = true;
    hg.frames(2);

    choose(&mut hg, 1, "Every item");
    assert!(hg.state.players[1].explorer_state.is_some() && hg.state.players[0].explorer_state.is_none());
    tap(&mut hg, 1, Button::RightTrigger);
    assert_eq!(hg.state.players[1].explorer_state.as_ref().unwrap().category, Some(ExplorerCategory::Blocks));
    tap(&mut hg, 1, Button::DPadDown);
    let name = framed(&hg);
    assert_eq!(name.len(), 1);
    tap(&mut hg, 0, Button::South);
    let bag = |hg: &HeadlessGame| -> Vec<String> {
        hg.state.players[1].inventory.slots_iter().flatten().map(|s| s.item.name(&hg.state.registry)).collect()
    };
    let before = bag(&hg).len();
    tap(&mut hg, 1, Button::South);
    let after = bag(&hg);
    assert!(after.contains(&name[0]) && after.len() <= before + 1, "{name:?}: {after:?}");
    tap(&mut hg, 1, Button::DPadRight);
    assert_ne!(framed(&hg), name, "right goes on down the list");
    tap(&mut hg, 1, Button::East);
    assert!(hg.state.players[1].explorer_state.is_none() && !hg.state.players[1].crafting_ui.open);

    // Over an open bag, View opens the same list and B comes back to the bag.
    tap(&mut hg, 1, Button::East);
    assert!(hg.state.players[1].crafting_ui.open);
    tap(&mut hg, 1, Button::Select);
    assert!(hg.state.players[1].explorer_state.is_some());
    tap(&mut hg, 1, Button::East);
    assert!(hg.state.players[1].explorer_state.is_none() && hg.state.players[1].crafting_ui.open);
}
