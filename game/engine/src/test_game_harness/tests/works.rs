//! Tier 3 S9-3 — the Foundation Stone through the REAL local game: a member of a Town places the stone with a
//! right-click, opens its window with Use, sees the Lighthouse's site pass and chooses it; the Work is recorded with
//! "Chose it", the window goes on showing it, and on a works beat the standalone phase runs after the falling
//! blocks, machines, physics and the Places phase (the mobs after it: the source-order pin in `works_site`).
//!
//! Setup shortcuts: the site is carved and the Town's numbers are set by hand (a Town takes hours of play to earn);
//! the sign-in is a thread binding (`persona_bound::bound_as`), so a sign-in elsewhere in the process cannot race
//! the window. Everything else is the real path: the click arms, the window, its holder and the pick.
use super::*;
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::ItemStack;
use crate::places::state::{PlaceKey, RungState, Stage, FULL};
use crate::play_mode::PlayMode;
use crate::sim_lend::order::{self, Mark};
use crate::sim_lend::SimSystem;
use crate::works::state::WorkKey;
use glam::Vec3;

fn aim(hg: &mut HeadlessGame, at: Vec3) {
    let d = (at - hg.state.players[0].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[0].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

/// Keep the Town a Town (the Places step recounts it as play goes on).
fn pin_town(hg: &mut HeadlessGame, key: PlaceKey) {
    let p = hg.state.world.places.places.get_mut(&key).expect("the Town stands");
    for r in &mut p.rungs {
        *r = RungState { progress: FULL, plentiful: true };
    }
    p.life = 800;
    p.life_known = true;
    p.was_alive = true;
    assert_eq!(p.stage(), Stage::Town);
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_member_picks_the_lighthouse_at_the_foundation_stone() {
    isolate_saves();
    let name = format!("works-pick-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world(&name);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let _signed_out = crate::persona_bound::bound_as(1, None);

    // The site: high ground 20 above sea level round the player, flat and clear for the footprint and the ring.
    let p = hg.state.players[0].player.pos;
    let base = crate::biome::SEA_LEVEL + 20;
    let stone = (p.x.floor() as i32, base, p.z.floor() as i32);
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            hg.state.world.set_block(x, base - 1, z, block::STONE);
            for y in base..crate::world::WORLD_HEIGHT {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    // A Town round it, seat 0 its founder (so one of its people). Its Hearth stands in the ring (8 columns east of
    // the stone, at the stone's layer: a ring column may stand up to b + 1), outside the footprint the Work needs
    // clear, and the Place is the Hearth's column's (it holds the whole site: 4 chunk columns each way).
    let hearth = (stone.0 + 8, base, stone.2);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    hg.state.world.places.found_hearth(key, Some(AuthorKey::Local(0)), hearth, 0).expect("founded");
    pin_town(&mut hg, key);
    // Seat 0 stands three blocks south of the stone's cell.
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 + 3.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    hg.frames(2);

    // Place the stone with a right-click on the floor under its cell: the real placement arm.
    let p0 = &mut hg.state.players[0];
    p0.inventory.set_slot(0, Some(ItemStack::new_block(block::WORK_STONE, 1)));
    p0.hotbar_slot = 0;
    aim(&mut hg, Vec3::new(stone.0 as f32 + 0.5, base as f32 - 0.05, stone.2 as f32 + 0.5));
    right_click(&mut hg);
    hg.frames(1);
    assert_eq!(hg.state.world.get_block(stone.0, stone.1, stone.2), block::WORK_STONE, "the Cornerstone stands");
    assert!(hg.state.world.works.is_empty(), "placing it chooses nothing");

    // Use on it opens the window, drawn in seat 0's viewport, with the Lighthouse's site passing.
    pin_town(&mut hg, key);
    aim(&mut hg, Vec3::new(stone.0 as f32 + 0.5, base as f32 + 0.5, stone.2 as f32 + 0.5));
    right_click(&mut hg);
    hg.frames(2);
    assert!(hg.state.players[0].open_work_stone.is_some(), "the window is open");
    let drawn = hg.state.renderer.egui.ctx.memory(|m| m.area_rect(egui::Id::new(("work_stone_window", 0usize))));
    assert!(drawn.is_some(), "and drawn");
    match hg.state.work_stone_view(0) {
        Some(crate::works_ui::StoneView::Choose { choices, .. }) => {
            // Every bundled Work is listed, each with its own site check.
            let ids: Vec<u8> = choices.iter().map(|c| c.id).collect();
            use crate::works::def::{AQUEDUCT, LIBRARY, LIGHTHOUSE, STATION};
            assert_eq!(ids, vec![LIGHTHOUSE, STATION, LIBRARY, AQUEDUCT]);
            assert_eq!(choices[2].refusal.as_deref(), Some(crate::works::site::SiteRefusal::NeedsAlwaysOn.line()), "this world ends with its game");
            assert_eq!((choices[0].id, choices[0].refusal.as_deref()), (crate::works::def::LIGHTHOUSE, None), "the site passes");
        }
        other => panic!("the list of Works: {other:?}"),
    }

    // The window's "Choose" (what its `StoneOutcome::Pick` calls): recorded, Chose it for the home credit.
    pin_town(&mut hg, key);
    let at = hg.state.choose_work(0, crate::works::def::LIGHTHOUSE).expect("the Lighthouse is chosen");
    let row = hg.state.world.works.get(at).expect("the row").clone();
    assert_eq!((row.place, row.stone, row.stage), (key, stone, 0));
    assert_eq!(row.deeds, vec![(crate::works::pick::DEED_CHOSE, 0, WorkKey::Home)], "Chose it, once");
    hg.frames(2);
    assert!(matches!(hg.state.work_stone_view(0), Some(crate::works_ui::StoneView::Chosen { stage: 0, raised: false, .. })), "the window shows it");
    assert!(hg.state.players[0].open_work_stone.is_some(), "and stays open");

    // A sign-in at seat 0 takes the window away.
    crate::persona_bound::rebind(2, Some([7; 32]));
    hg.frames(2);
    assert!(hg.state.players[0].open_work_stone.is_none(), "another sign-in: the window closed");
    crate::persona_bound::rebind(1, None);

    // The standalone works phase, on a beat: after falling blocks, machines, physics and the Places phase.
    let rec = order::record();
    let mut beats = 0;
    for _ in 0..40 {
        let _ = rec.take();
        hg.ticks(1);
        let marks = rec.take();
        if let Some(w) = marks.iter().position(|m| *m == Mark::System(SimSystem::Works)) {
            beats += 1;
            for before in [Mark::System(SimSystem::FallingBlocks), Mark::System(SimSystem::Machines), Mark::System(SimSystem::Places), Mark::Physics] {
                let i = marks.iter().rposition(|m| *m == before).unwrap_or_else(|| panic!("{before:?} ran on the beat: {marks:?}"));
                assert!(i < w, "{before:?} before Works: {marks:?}");
            }
            // The mobs: a standalone tick asks `sim_runs(MobAi)` near its start (game_loop.rs, `runs_mob_ai`) and
            // runs them after the works phase, so their mark is not where they run; the source-order pin in
            // `test_integration::works_site` checks that `mob_ai` follows the works call.
        }
    }
    assert_eq!(beats, 2, "every 20 ticks");
    assert_eq!(hg.state.world.works.len(), 1, "the Work stands");
}

/// Aim seat `seat` at `at`.
fn aim_seat(hg: &mut HeadlessGame, seat: usize, at: Vec3) {
    let d = (at - hg.state.players[seat].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[seat].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

/// Seat 1's Use: its controller's left trigger (seat 0 is the keyboard, so seat 1 reads pad 0).
fn seat_one_use(hg: &mut HeadlessGame) {
    hg.state.players[1].place_cooldown = 0;
    hg.state.gamepad.pad_for_test(0).left_trigger = 1.0;
    hg.frames(1);
    hg.state.gamepad.pad_for_test(0).left_trigger = 0.0;
    hg.frames(2);
}

/// S9-3 fix round (review major 4) — split-screen: seat 1, one of the Town's people, opens the Cornerstone window
/// with its controller's Use; its controller's Back (B) closes it (before the fix the press was spent on the
/// workstation no-op and the window stayed); opened again, the REAL "Choose Lighthouse" button, pressed through the
/// frame's egui input, chooses the Work for the home credit.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_seat_one_closes_the_cornerstone_with_its_controller_back_and_chooses_with_the_real_button() {
    use super::plaque_window::{click_words, shown_at};
    isolate_saves();
    let name = format!("works-seat1-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world(&name);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let _signed_out = crate::persona_bound::bound_as(1, None);

    let p = hg.state.players[0].player.pos;
    let base = crate::biome::SEA_LEVEL + 20;
    let stone = (p.x.floor() as i32, base, p.z.floor() as i32);
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            hg.state.world.set_block(x, base - 1, z, block::STONE);
            for y in base..crate::world::WORLD_HEIGHT {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    let hearth = (stone.0 + 8, base, stone.2);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    hg.state.world.places.found_hearth(key, Some(AuthorKey::Local(0)), hearth, 0).expect("founded");
    hg.state.world.places.places.get_mut(&key).unwrap().members.insert(
        AuthorKey::Local(1),
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() },
    );
    pin_town(&mut hg, key);
    hg.state.world.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    // Seat 0 three blocks south of the stone, seat 1 three blocks north, both on the floor.
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 + 3.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    assert_eq!(hg.state.add_local_seat(Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 - 2.5)), 1);
    hg.state.gamepad.pad_for_test(0);
    hg.frames(2);
    let centre = Vec3::new(stone.0 as f32 + 0.5, base as f32 + 0.5, stone.2 as f32 + 0.5);

    // Use from seat 1's controller opens its window.
    pin_town(&mut hg, key);
    aim_seat(&mut hg, 1, centre);
    seat_one_use(&mut hg);
    assert!(hg.state.players[1].open_work_stone.is_some(), "seat 1's window is open");
    assert!(hg.state.players[0].open_work_stone.is_none(), "seat 0's is not");

    // Its controller's Back closes it.
    hg.state.gamepad.press_b_for_test(0);
    hg.frames(3);
    assert!(hg.state.players[1].open_work_stone.is_none(), "B closed seat 1's Cornerstone window");
    assert!(!hg.state.players[1].crafting_ui.open, "and opened nothing else");

    // Opened again, the drawn "Choose Lighthouse" button, clicked through egui, chooses the Work.
    pin_town(&mut hg, key);
    aim_seat(&mut hg, 1, centre);
    seat_one_use(&mut hg);
    assert!(hg.state.players[1].open_work_stone.is_some(), "open again");
    let words = format!("Choose {}", crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap().name);
    assert!(shown_at(&hg, &words).is_some(), "the button is drawn");
    pin_town(&mut hg, key);
    click_words(&mut hg, &words, 0);
    let at = hg.state.world.works.at_stone(stone).expect("the Lighthouse is chosen by the button");
    let row = hg.state.world.works.get(at).unwrap().clone();
    assert_eq!((row.place, row.stage), (key, 0));
    assert_eq!(row.deeds, vec![(crate::works::pick::DEED_CHOSE, 0, WorkKey::Home)], "seat 1 chooses as the home credit");
    assert!(matches!(hg.state.work_stone_view(1), Some(crate::works_ui::StoneView::Chosen { stage: 0, .. })), "the window shows it");
}

/// Tier 3 S9-4 — the footing through the REAL local game: the Lighthouse chosen, seat 0 lays one footing block by
/// hand with a right-click (the placement arm counts it for the home credit), then the window's real "Build the
/// footing" button starts the stage build (a living Town's Stone is free, so it locks the two glass only); the
/// place's crew raises the footing on the standalone machine sweep, the anchor ends with no Architect's Plaque and
/// nothing left over, and on the next works beats the Build step completes ("Laid the footing" for the starter) and
/// the window offers the tower.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_footing_rises_with_the_crew_and_no_plaque() {
    use super::plaque_window::{click_words, shown_at};
    isolate_saves();
    let name = format!("works-footing-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world(&name);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let _signed_out = crate::persona_bound::bound_as(1, None);

    let p = hg.state.players[0].player.pos;
    let base = crate::biome::SEA_LEVEL + 20;
    let stone = (p.x.floor() as i32, base, p.z.floor() as i32);
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            hg.state.world.set_block(x, base - 1, z, block::STONE);
            for y in base..crate::world::WORLD_HEIGHT {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    let hearth = (stone.0 + 8, base, stone.2);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    hg.state.world.places.found_hearth(key, Some(AuthorKey::Local(0)), hearth, 0).expect("founded");
    pin_town(&mut hg, key);
    hg.state.world.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    // Seat 0 in the footing's hall, three blocks south of the stone.
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 + 3.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    hg.frames(2);
    let centre = Vec3::new(stone.0 as f32 + 0.5, base as f32 + 0.5, stone.2 as f32 + 0.5);
    aim(&mut hg, centre);
    right_click(&mut hg);
    hg.frames(2);
    pin_town(&mut hg, key);
    hg.state.choose_work(0, crate::works::def::LIGHTHOUSE).expect("chosen");
    hg.state.close_work_stone(0);

    // One footing block laid by hand: a wall cell beside the south door (stage cell (7, 0, 11)).
    let wall = (stone.0 + 1, base, stone.2 + 5);
    let at = hg.state.world.works.at_stone(stone).unwrap();
    let def = crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap();
    let cells = crate::works::build::build_cells(def, hg.state.world.works.get(at).unwrap()).unwrap().2;
    assert!(cells.contains(&(wall, block::COBBLESTONE)), "a footing Build cell");
    let p0 = &mut hg.state.players[0];
    p0.inventory.set_slot(0, Some(ItemStack::new_block(block::COBBLESTONE, 1)));
    p0.hotbar_slot = 0;
    p0.place_cooldown = 0;
    aim(&mut hg, Vec3::new(wall.0 as f32 + 0.5, base as f32 - 0.05, wall.2 as f32 + 0.5));
    right_click(&mut hg);
    hg.frames(1);
    assert_eq!(hg.state.world.get_block(wall.0, wall.1, wall.2), block::COBBLESTONE, "laid by hand");
    let row = hg.state.world.works.get(at).unwrap().clone();
    assert_eq!(row.laid, vec![(WorkKey::Home, vec![wall])], "the placement arm counts the cell for the home credit");

    // The bag for the rest, and the window's real button.
    let p0 = &mut hg.state.players[0];
    for i in 0..36 {
        p0.inventory.set_slot(i, None);
    }
    p0.inventory.set_slot(0, Some(ItemStack::new_block(block::GLASS, 2)));
    pin_town(&mut hg, key);
    aim(&mut hg, centre);
    right_click(&mut hg);
    hg.frames(2);
    assert!(hg.state.players[0].open_work_stone.is_some(), "the window is open");
    match hg.state.work_stone_view(0) {
        Some(crate::works_ui::StoneView::Chosen { build: Some(crate::works_ui::BuildOffer::Start { label, quote, .. }), .. }) => {
            assert_eq!(label, "Build the footing");
            assert_eq!(quote, vec![(block::GLASS, 2)], "the Town's Stone is free; the glass is paid");
        }
        other => panic!("the Build offer: {other:?}"),
    }
    assert!(shown_at(&hg, "Build the footing").is_some(), "the button is drawn");
    pin_town(&mut hg, key);
    click_words(&mut hg, "Build the footing", 0);
    let row = hg.state.world.works.get(at).unwrap().clone();
    let anchor = row.stage_anchor.expect("the stage build started");
    assert_eq!(row.stage_starter, Some(WorkKey::Home));
    assert!(matches!(
        hg.state.work_stone_view(0),
        Some(crate::works_ui::StoneView::Chosen { build: Some(crate::works_ui::BuildOffer::UnderWay { may_stop: true, crew: true }), .. })
    ));
    assert!(hg.state.world.construction_anchors.contains_key(&anchor));

    // The crew raises it on the standalone machine sweep.
    hg.state.close_work_stone(0);
    let mut n = 0;
    while hg.state.world.construction_anchors.contains_key(&anchor) && n < 1200 {
        pin_town(&mut hg, key);
        hg.ticks(4);
        n += 4;
    }
    assert!(!hg.state.world.construction_anchors.contains_key(&anchor), "the footing finished in {n} ticks");
    let mut cob = 0;
    let mut plaques = 0;
    for x in stone.0 - 6..=stone.0 + 6 {
        for z in stone.2 - 6..=stone.2 + 6 {
            for y in base..base + 40 {
                let b = hg.state.world.get_block(x, y, z);
                cob += usize::from(b == block::COBBLESTONE && y < base + 8);
                plaques += usize::from(b == block::ARCHITECT_PLAQUE);
            }
        }
    }
    assert_eq!(cob, 543, "the footing stands");
    assert_eq!(plaques, 0, "no Architect's Plaque");
    assert!(hg.state.world.architect_plaques.is_empty());
    let spilt: u32 = hg
        .state
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, e)| e.stack.item == crate::item::Item::Block(block::COBBLESTONE))
        .map(|(_, e)| u32::from(e.stack.count))
        .sum();
    assert_eq!(spilt, 0, "nothing is left over");
    assert_eq!(crate::plan::inventory_block_count(&hg.state.players[0].inventory, block::GLASS), 0, "the glass went into the footing");

    // The works beats complete the Build step.
    for _ in 0..3 {
        pin_town(&mut hg, key);
        hg.ticks(20);
    }
    let row = hg.state.world.works.get(at).unwrap().clone();
    assert_eq!((row.stage, row.step), (1, 0), "the tower is next");
    assert!(row.deeds.contains(&(crate::works::build::DEED_LAID, 0, WorkKey::Home)), "Laid the footing, for the starter");
    pin_town(&mut hg, key);
    aim(&mut hg, centre);
    right_click(&mut hg);
    hg.frames(2);
    assert!(
        matches!(hg.state.work_stone_view(0), Some(crate::works_ui::StoneView::Chosen { build: Some(crate::works_ui::BuildOffer::Start { ref label, .. }), .. }) if label == "Build the tower"),
        "the window offers the tower"
    );
}

/// Tier 3 S9-5 — a Keystone through the REAL local placement arm: the Lighthouse at its Keystones step (its footing
/// and tower laid by hand, the standalone works beats complete both Build steps), seat 0 (signed out: the home
/// credit) right-clicks a Keystone into a socket: the judge before the take, the write, the judged setter committed
/// (`Person(Home)`, one item taken). A second Keystone into another socket by the same person, with no villager hand
/// ready, is refused before anything is taken ("Someone else must set this one."): no item, no block, no setter. The
/// window shows the Keystones row, and a Survival break of the set Keystone is refused.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_seat_sets_a_keystone_and_a_second_is_refused() {
    isolate_saves();
    let name = format!("works-keystone-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world(&name);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 2;
    let _signed_out = crate::persona_bound::bound_as(1, None);

    let p = hg.state.players[0].player.pos;
    let base = crate::biome::SEA_LEVEL + 20;
    let stone = (p.x.floor() as i32, base, p.z.floor() as i32);
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            hg.state.world.set_block(x, base - 1, z, block::STONE);
            for y in base..crate::world::WORLD_HEIGHT {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    let hearth = (stone.0 + 8, base, stone.2);
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    hg.state.world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    hg.state.world.places.found_hearth(key, Some(AuthorKey::Local(0)), hearth, 0).expect("founded");
    pin_town(&mut hg, key);
    hg.state.world.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 + 3.5);
    hg.frames(2);
    let centre = Vec3::new(stone.0 as f32 + 0.5, base as f32 + 0.5, stone.2 as f32 + 0.5);
    aim(&mut hg, centre);
    right_click(&mut hg);
    hg.frames(2);
    pin_town(&mut hg, key);
    hg.state.choose_work(0, crate::works::def::LIGHTHOUSE).expect("chosen");
    hg.state.close_work_stone(0);
    let at = hg.state.world.works.at_stone(stone).unwrap();
    let def = crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap();

    // The footing, then the tower, laid by hand; the standalone works beats complete each Build step.
    for want in [(1u8, 0u8), (1, 1)] {
        let cells = crate::works::build::build_cells(def, hg.state.world.works.get(at).unwrap()).unwrap().2;
        for (c, b) in cells {
            hg.state.world.set_block(c.0, c.1, c.2, b);
            hg.state.world.set_placed(c.0, c.1, c.2, true);
        }
        for _ in 0..4 {
            pin_town(&mut hg, key);
            hg.ticks(20);
        }
        let row = hg.state.world.works.get(at).unwrap();
        assert_eq!((row.stage, row.step), want);
    }

    // Seat 0 on a pad inside the tower at the sockets' layer, a block under each of two sockets to place against.
    let s0 = (stone.0, base + 19, stone.2 - 4);
    let s1 = (stone.0 + 4, base + 19, stone.2);
    let me = (stone.0 + 1, base + 19, stone.2 - 1);
    for c in [s0, s1, me] {
        hg.state.world.set_block(c.0, c.1 - 1, c.2, block::STONE);
    }
    hg.state.players[0].player.pos = Vec3::new(me.0 as f32 + 0.5, me.1 as f32, me.2 as f32 + 0.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    hg.frames(2);
    let p0 = &mut hg.state.players[0];
    for i in 0..36 {
        p0.inventory.set_slot(i, None);
    }
    p0.inventory.set_slot(0, Some(ItemStack::new_block(block::WORK_KEYSTONE, 2)));
    p0.hotbar_slot = 0;
    let top = |c: (i32, i32, i32)| Vec3::new(c.0 as f32 + 0.5, c.1 as f32 - 0.02, c.2 as f32 + 0.5);
    pin_town(&mut hg, key);
    aim(&mut hg, top(s0));
    right_click(&mut hg);
    hg.frames(1);
    assert_eq!(hg.state.world.get_block(s0.0, s0.1, s0.2), block::WORK_KEYSTONE, "set by the arm");
    let row = hg.state.world.works.get(at).unwrap().clone();
    assert_eq!(row.sockets, vec![(0, crate::works::state::Setter::Person(WorkKey::Home))], "the judged setter, committed");
    assert_eq!(crate::plan::inventory_block_count(&hg.state.players[0].inventory, block::WORK_KEYSTONE), 1, "one taken");

    // A second, with no villager hand ready: refused before anything is taken.
    hg.state.toast = None;
    aim(&mut hg, top(s1));
    right_click(&mut hg);
    hg.frames(1);
    assert_eq!(hg.state.world.get_block(s1.0, s1.1, s1.2), block::AIR, "nothing written");
    assert_eq!(crate::plan::inventory_block_count(&hg.state.players[0].inventory, block::WORK_KEYSTONE), 1, "nothing taken");
    assert_eq!(hg.state.world.works.get(at).unwrap().sockets.len(), 1, "no setter");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::works::sockets::SOMEONE_ELSE));
    assert_eq!(crate::works::sockets::break_refusal(&hg.state.world, s0), Some(crate::works::sockets::KEYSTONES_HOLD), "a set Keystone holds");

    // The window's Keystones row.
    hg.state.players[0].player.pos = Vec3::new(stone.0 as f32 + 0.5, base as f32, stone.2 as f32 + 3.5);
    hg.frames(2);
    pin_town(&mut hg, key);
    aim(&mut hg, centre);
    right_click(&mut hg);
    hg.frames(2);
    match hg.state.work_stone_view(0) {
        Some(crate::works_ui::StoneView::Chosen { keystones: Some(k), .. }) => assert_eq!((k.set, k.count, k.hand_ready), (1, 4, false)),
        other => panic!("the Keystones row: {other:?}"),
    }
}
