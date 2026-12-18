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

/// Let a window that has just opened finish fading in, so its frame is drawn in its own gold.
fn shown(hg: &mut HeadlessGame) {
    std::thread::sleep(std::time::Duration::from_millis(250));
    hg.frames(2);
}

fn choose(hg: &mut HeadlessGame, pad: usize, words: &str) {
    tap(hg, pad, Button::Select);
    shown(hg);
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
    shown(&mut hg);
    walk_to(&mut hg, 0, "📍 Pin map centre", |_| {});
    tap(&mut hg, 0, Button::South);
    assert_eq!(hg.state.world.waypoints.len(), pins + 1);
    tap(&mut hg, 0, Button::East);
    assert!(!hg.state.map_screen.open && !hg.state.players[0].crafting_ui.open);

    choose(&mut hg, 0, "Challenges");
    assert!(hg.state.challenge_board_open);
    shown(&mut hg);
    tap(&mut hg, 0, Button::DPadDown);
    assert_eq!(framed(&hg), ["Start"]);
    tap(&mut hg, 0, Button::East);
    assert!(!hg.state.challenge_board_open && !hg.state.players[0].crafting_ui.open);

    hg.state.is_commands_enabled = true;
    choose(&mut hg, 0, "Commands");
    assert_eq!(hg.state.players[0].pad_menu, Some(PadMenu::Commands));
    shown(&mut hg);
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
    shown(&mut hg);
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

/// Placing a Plan with a controller alone: the shoulders turn it and leave the hotbar, RT keeps the place, B goes back
/// from the choice of how to build, and the D-pad and A take a guided build.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_controller_turns_a_plan_and_chooses_how_to_build_it() {
    let mut hg = rig("pad-plan");
    hg.state.is_creative = true;
    let place = |hg: &mut HeadlessGame| {
        let p = &mut hg.state.players[0];
        p.inventory.clear();
        let plan = super::plaque_window::design("Held drawing", 3);
        p.inventory.set_slot(0, Some(crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(plan)), count: 1 }));
        p.hotbar_slot = 0;
        let anchor = (p.player.pos.x as i32 + 3, p.player.pos.y as i32 - 1, p.player.pos.z as i32 + 3);
        p.ghost_state = Some(crate::plan::GhostState { plan_hotbar_slot: 0, rotations: 0, anchor, toast_state: Default::default() });
        // Look up, so the place stays where it was put.
        p.camera.pitch = 1.4;
        hg.frames(2);
    };
    let turned = |hg: &HeadlessGame| hg.state.players[0].ghost_state.map(|g| g.rotations);
    place(&mut hg);
    tap(&mut hg, 0, Button::RightTrigger);
    tap(&mut hg, 0, Button::RightTrigger);
    assert_eq!(turned(&hg), Some(2));
    tap(&mut hg, 0, Button::LeftTrigger);
    assert_eq!(turned(&hg), Some(1));
    assert_eq!(hg.state.players[0].hotbar_slot, 0, "the shoulders leave the hotbar alone");
    tap(&mut hg, 0, Button::Select);
    assert!(hg.state.players[0].pad_menu.is_none(), "the menu waits until the Plan is down");

    let build = |hg: &mut HeadlessGame| {
        hg.state.gamepad.trigger_for_test(0, Button::RightTrigger2, 1.0);
        hg.frames(1);
        hg.state.gamepad.trigger_for_test(0, Button::RightTrigger2, 0.0);
        hg.frames(2);
        assert!(hg.state.players[0].pending_build_choice.is_some(), "{:?}", turned(hg));
        shown(hg);
    };
    build(&mut hg);
    tap(&mut hg, 0, Button::East);
    let p = &hg.state.players[0];
    assert!(p.pending_build_choice.is_none() && !p.crafting_ui.open, "B only goes back");
    assert!(hg.state.build_guide.is_none());

    place(&mut hg);
    build(&mut hg);
    walk_to(&mut hg, 0, "Guide me — layer by layer", |_| {});
    tap(&mut hg, 0, Button::South);
    assert!(hg.state.players[0].pending_build_choice.is_none());
    assert!(hg.state.build_guide.is_some());
}

/// Pictures of the menu, the commands, the Map, the list and the Challenges, for a person to look at.
/// Run: PAD_SHOTS=<dir> cargo test --lib -- --ignored --test-threads=1 pad_menu_shots
#[test]
#[ignore = "writes pictures: needs a GPU adapter and PAD_SHOTS"]
fn pad_menu_shots() {
    use crate::pad_menu::Offered;
    use crate::window_pad::{offer, PadInput};
    let Ok(out) = std::env::var("PAD_SHOTS") else { return };
    let mut hg = rig("pad-shots");
    hg.state.toggle_map();
    hg.state.refresh_map_screen();
    let st = &mut hg.state;
    let full = crate::screen::ViewportRect { x: 0, y: 0, width: st.renderer.width, height: st.renderer.height };
    let half = crate::screen::ViewportRect { x: full.width / 2, width: full.width / 2, ..full };
    let offered = Offered { first_seat: true, map: true, commands: true };
    let entries = crate::inventory_explorer::enumerate_all_items(&st.registry);
    let rows: Vec<_> = crate::scenario::challenge_listing()
        .iter()
        .map(|(name, display)| crate::challenge_board_ui::ChallengeRow { name, display: display.clone() })
        .collect();
    for name in ["menu", "commands", "map", "items", "items-half", "challenges"] {
        let path = format!("{out}/{name}.png");
        let mut explorer = crate::inventory_explorer::ExplorerState::from_pad();
        for frame in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            let input = PadInput { step: i8::from(frame == 2 || frame == 4), ..PadInput::default() };
            let (registry, inventory, map, keys) =
                (&st.registry, &st.players[0].inventory, &st.map_screen, st.input.bindings());
            let (pos, waypoints) = (st.players[0].player.pos, &st.world.waypoints);
            st.renderer.render_view_to_png(&path, 0, |ctx, _| {
                let seat = usize::from(name == "items-half");
                offer(ctx, seat, egui::Id::new(name), input);
                match name {
                    "menu" => _ = crate::pad_menu::draw(ctx, &full, seat, PadMenu::Main, offered),
                    "commands" => _ = crate::pad_menu::draw(ctx, &full, seat, PadMenu::Commands, offered),
                    "map" => {
                        _ = crate::map_ui::draw_map_screen(
                            ctx, full.width as f32, full.height as f32, map.texture.as_ref(), map.centre, map.bpp, pos, waypoints, true,
                        )
                    }
                    "challenges" => _ = crate::challenge_board_ui::show_challenge_board(ctx, &rows, None, keys),
                    _ => {
                        let vp = if seat == 1 { &half } else { &full };
                        _ = crate::inventory_explorer::draw_inventory_explorer(
                            ctx, vp, seat, seat == 0, inventory, registry, &mut explorer, &entries,
                        )
                    }
                }
            });
        }
    }
}
