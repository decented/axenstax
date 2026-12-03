//! Playtest 12-01 (P3, owner "Two-block bed") — the bed through the REAL game: the place arm, the
//! break arms and the sleep arm in `game_loop.rs`, driven by a click, standalone and
//! `--solo-hosted`; and a joined client's place arm against a real hosted server.
use super::*;
use crate::bed::{foot_meta, head_meta};
use crate::block::{AIR, BED, STONE};
use crate::item::{Item, ItemStack};
use crate::local_routing::LocalRouting;
use crate::meta::Facing;
use glam::Vec3;

fn aim_at(hg: &mut HeadlessGame, at: Vec3) {
    let d = (at - hg.state.players[0].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[0].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

fn floor_of(cell: [i32; 3]) -> Vec3 {
    Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 - 0.05, cell[2] as f32 + 0.5)
}

fn cell(hg: &HeadlessGame, c: [i32; 3]) -> (u16, u8) {
    (hg.state.world.get_block(c[0], c[1], c[2]), hg.state.world.meta_at(c[0], c[1], c[2]))
}

/// Beds in seat 0's bag and on the local ground.
fn beds(hg: &HeadlessGame) -> u32 {
    let bag: u32 = hg.state.players[0].inventory.slots_iter().flatten().filter(|s| s.item == Item::Block(BED)).map(|s| u32::from(s.count)).sum();
    bag + ground_units(&hg.state.ecs, &Item::Block(BED))
}

fn break_cell(hg: &mut HeadlessGame, c: [i32; 3]) {
    aim_at(hg, Vec3::new(c[0] as f32 + 0.5, c[1] as f32 + 0.3, c[2] as f32 + 0.5));
    hg.state.input.cursor_captured = true;
    hg.state.input.left_held = true;
    for _ in 0..400 {
        hg.state.tick_accumulator = crate::TICK_DURATION;
        hg.frames(1);
        if hg.state.world.get_block(c[0], c[1], c[2]) != BED {
            break;
        }
    }
    hg.state.input.left_held = false;
    hg.frames(2);
}

/// A seat places a bed looking East: the foot where it clicked, the head one block further East,
/// one bed taken; with no room it is refused before it is taken; breaking the head clears both
/// and gives back exactly one bed; the foot sleeps (spawn set) at night. Standalone and solo-hosted.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_bed_is_placed_facing_the_player_and_breaks_whole() {
    for routing in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        isolate_saves();
        let name = format!("bed-{routing:?}");
        let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
        let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
        hg.state.difficulty = "peaceful".into();
        hg.state.ecs.clear();
        hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
        let feet = clear_pad(&mut hg, None);
        hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_block(BED, 2)));
        hg.state.players[0].hotbar_slot = 0;
        let foot = [feet[0] + 2, feet[1], feet[2]];
        let head = [feet[0] + 3, feet[1], feet[2]];

        // No room: the head cell is taken. Nothing placed, nothing taken.
        hg.state.world.set_block(head[0], head[1], head[2], STONE);
        aim_at(&mut hg, floor_of(foot));
        right_click(&mut hg);
        assert_eq!(cell(&hg, foot).0, AIR, "{routing:?}: no room, no bed");
        assert_eq!(beds(&hg), 2, "{routing:?}: nothing taken");
        assert!(hg.state.toast.as_ref().is_some_and(|(t, _)| t == crate::bed::NO_ROOM_TOAST), "{routing:?}: told why");

        // Room: a whole bed, pointing the way the player looks.
        hg.state.world.set_block(head[0], head[1], head[2], AIR);
        hg.frames(1);
        aim_at(&mut hg, floor_of(foot));
        right_click(&mut hg);
        hg.frames(2);
        assert_eq!(cell(&hg, foot), (BED, foot_meta(Facing::East)), "{routing:?}: the foot where it clicked");
        assert_eq!(cell(&hg, head), (BED, head_meta(Facing::East)), "{routing:?}: the head one block East");
        assert!(hg.state.world.is_placed(head[0], head[1], head[2]), "{routing:?}: the head is player-placed");
        assert_eq!(hg.state.players[0].inventory.slot(0).map(|s| s.count), Some(1), "{routing:?}: one bed taken");

        // Either half sleeps: the foot at night sets the spawn there.
        let step = hg.state.world_time_step;
        hg.state.write_clock(0, step);
        aim_at(&mut hg, Vec3::new(foot[0] as f32 + 0.5, foot[1] as f32 + 0.3, foot[2] as f32 + 0.5));
        right_click(&mut hg);
        hg.frames(2);
        assert_eq!(hg.state.players[0].spawn_pos, crate::item_actions::bed_spawn(foot), "{routing:?}: the foot set the spawn");

        // Breaking the head takes the foot with it and gives back ONE bed.
        break_cell(&mut hg, head);
        hg.frames(5);
        assert_eq!(cell(&hg, head).0, AIR, "{routing:?}: the head is gone");
        assert_eq!(cell(&hg, foot), (AIR, 0), "{routing:?}: and its foot");
        assert_eq!(beds(&hg), 2, "{routing:?}: one bed back, not two");

        // A bed from before (meta 0) is a single bed: it breaks alone and gives one bed back.
        let old = [feet[0] - 2, feet[1], feet[2]];
        hg.state.world.place_player_block(old[0], old[1], old[2], BED);
        hg.state.world.set_meta((old[0], old[1], old[2]), 0);
        break_cell(&mut hg, old);
        hg.frames(5);
        assert_eq!(cell(&hg, old).0, AIR, "{routing:?}: the old bed broke");
        assert_eq!(beds(&hg), 3, "{routing:?}: it gave one bed");
    }
}

/// A joined (Mirror) client's REAL place arm: both halves predicted, only the foot sent, the server
/// derives the head; the server's copy pays one bed.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joiners_bed_reaches_the_server_whole() {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client("bed");
    let feet = clear_pad(&mut hg, Some(&mut server));
    let stack = ItemStack::new_block(BED, 2);
    hg.state.players[0].inventory.set_slot(0, Some(stack.clone()));
    server.server.players[slot].inventory.set_slot(0, Some(stack));
    hg.state.players[0].hotbar_slot = 0;
    harness_step(&mut server, &mut hg);
    let foot = [feet[0] + 2, feet[1], feet[2]];
    let head = [feet[0] + 3, feet[1], feet[2]];
    aim_at(&mut hg, floor_of(foot));
    right_click(&mut hg);
    assert_eq!(cell(&hg, head), (BED, head_meta(Facing::East)), "the client predicted the head");
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    let w = &server.server.world;
    assert_eq!((w.get_block(foot[0], foot[1], foot[2]), w.meta_at(foot[0], foot[1], foot[2])), (BED, foot_meta(Facing::East)));
    assert_eq!((w.get_block(head[0], head[1], head[2]), w.meta_at(head[0], head[1], head[2])), (BED, head_meta(Facing::East)), "the server derived the head");
    let sp = &server.server.players[slot];
    assert_eq!(sp.inventory.slot(0).map(|s| s.count), Some(1), "the server's copy paid one bed");
    assert_eq!((sp.possession.matched, sp.possession.mismatched), (1, 0), "the foot paid for the bed");
    assert_eq!(cell(&hg, head), (BED, head_meta(Facing::East)), "the client's head stands");
}
