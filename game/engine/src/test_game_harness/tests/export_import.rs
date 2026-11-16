//! Spec "Between Worlds and Safeguarding" §1 item 2, the host's half, through the
//! real game: an exported world's Plot, once imported, is its importer's seat 0
//! to break in Survival (the joined half, a verified joiner refused, is
//! `test_integration/export_import.rs`).
//!
//! The world arrives the way a player gets it: packed with `pack_world_for_export`,
//! written by `import_world_native`, then entered through the real world-entry
//! flow. The break is the client game's own break arm (hold the left button on
//! the aimed block), judged by the same Plot gate a joiner meets.
use super::*;
use crate::block;
use crate::item::ItemStack;
use crate::local_routing::LocalRouting;
use crate::plot::{PlotData, PlotOwner};
use crate::play_mode::PlayMode;
use crate::save::{WorldMeta, WorldSave};
use crate::world::World;
use crate::world_archive::pack_world_for_export;

/// Hold the left button on the aimed block for up to `frames` frames.
fn hold_break(hg: &mut HeadlessGame, cell: [i32; 3], frames: u32) {
    hg.state.input.cursor_captured = true;
    hg.state.input.left_held = true;
    for _ in 0..frames {
        hg.state.tick_accumulator = crate::TICK_DURATION;
        hg.frames(1);
        if hg.state.world.get_block(cell[0], cell[1], cell[2]) == block::AIR {
            break;
        }
    }
    hg.state.input.left_held = false;
    hg.frames(1);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_an_imported_exports_plot_is_the_hosts_to_break() {
    isolate_saves();
    // An export whose one Plot was owned by a signed-in key, centred on the spawn.
    let owner_npub = crate::hosted_server::pubkey_to_npub(&[0x42; 32]);
    let mut save: WorldSave = crate::world_archive::tests::minimal_world_save(1);
    save.plots = vec![PlotData::from_marker(PlotOwner::Npub(owner_npub), 0, 64, 0)];
    let archive = pack_world_for_export(&WorldMeta::new("imported claims"), save, &World::new(), &[]).expect("export");
    let name = crate::native_world_io::import_world_native(&archive).expect("import");

    let mut game = HeadlessGame::boot_into_world_routed(&name, LocalRouting::Standalone);
    game.state.ecs.clear();
    game.state.set_play_mode(PlayMode::Survival);
    let feet = clear_pad(&mut game, None);
    let centre = |c: [i32; 3]| glam::Vec3::new(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5);

    // The imported Plot is the host's own, and the host stands in it.
    let plot = game.state.world.plot_at_column(feet[0], feet[2]).expect("the host stands in the imported Plot").clone();
    assert_eq!(plot.owner, PlotOwner::LocalPlayer(0), "the export handed the Plot to seat 0");
    assert!(game.state.world.plots.len() == 1);

    // Two dirt blocks inside it, set up by world edits (not breaks).
    game.state.players[0].inventory.set_slot(0, Some(ItemStack::new_block(block::DIRT, 8)));
    let mine = [feet[0], feet[1] - 1, feet[2] - 2];
    let other = [feet[0] - 2, feet[1], feet[2] - 2];
    game.state.world.set_block(mine[0], mine[1] + 1, mine[2], block::DIRT);
    let mine = [mine[0], mine[1] + 1, mine[2]];
    game.state.world.set_block(other[0], other[1], other[2], block::DIRT);

    // Survival, seat 0: a real break of a block inside the Plot goes through.
    aim_at(&mut game, centre(mine));
    hold_break(&mut game, mine, 600);
    assert_eq!(game.state.world.get_block(mine[0], mine[1], mine[2]), block::AIR, "the host breaks inside its imported Plot");

    // Control: the same break inside a Plot that is another seat's is refused,
    // so the test above would notice a gate that let everyone through.
    game.state.world.plots[0].owner = PlotOwner::LocalPlayer(1);
    aim_at(&mut game, centre(other));
    hold_break(&mut game, other, 600);
    assert_eq!(game.state.world.get_block(other[0], other[1], other[2]), block::DIRT, "another seat's Plot stands");
}
