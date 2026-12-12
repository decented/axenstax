use super::*;
use crate::block::WoodSpecies;
use crate::container_window::{ContainerData, ContainerKind, ContainerRef, SharedContainer};
use crate::item::ItemStack;
use crate::meta::Facing;
use crate::places::state::PlaceKey;
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::protocol::ContainerOpenedPacket;

const MILL: Cell = (8, 64, 8);
const ABOVE: Cell = (8, 65, 8);
const BELOW: Cell = (8, 63, 8);
const LEVER: Cell = (9, 64, 8);

fn set(w: &mut World, cell: Cell, id: BlockId) {
    w.set_block(cell.0, cell.1, cell.2, id);
}

fn mill_world(id: BlockId) -> World {
    let mut w = World::new();
    set(&mut w, MILL, id);
    let kind = crate::power::device_kind_for_block(id).unwrap();
    w.insert_power_device(MILL, PowerDeviceData::new(kind, Facing::North));
    works::follow_block(&mut w, MILL, block::AIR, id);
    set(&mut w, LEVER, block::LEVER);
    let mut d = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    d.on = true;
    w.insert_power_device(LEVER, d);
    if id == block::STONE_MILL {
        set(&mut w, BELOW, block::STONE);
        set(&mut w, ABOVE, block::CHEST);
    } else {
        set(&mut w, BELOW, block::CHEST);
    }
    w
}

fn filled(tier: ChestTier, id: BlockId) -> ChestData {
    let mut chest = ChestData::for_tier(tier);
    chest.slots.fill(Some(ItemStack::new_block(id, 64)));
    chest
}

fn beat(w: &mut World, now: u64) {
    let machine = w.places.machines.get_mut(&MILL).unwrap();
    machine.timer = works::period_of(machine.kind).unwrap() - crate::sim_clock::MACHINE_BEAT as u32;
    mill::tick(w, now, &mut Vec::new());
}

fn detail(w: &World, now: u64) -> &'static str {
    MillView::default().read(w, MILL, false, now).unwrap().detail
}

fn stocked(w: &World, now: u64) -> bool {
    stock::StockCheck::default()
        .grove_if_stocked(w, PlaceKey::new(0, 0), MILL, &w.places.machines[&MILL], now)
        .is_some()
}

#[test]
fn stone_store_rests_only_after_a_real_output_and_stays_read_only() {
    let mut w = mill_world(block::STONE_MILL);
    assert_eq!(detail(&w, 0), "Powered · output above");
    assert!(
        w.chest_at(ABOVE).is_none(),
        "no entity until the first opening or output"
    );
    w.insert_chest(ABOVE, filled(ChestTier::Wood, block::COBBLESTONE));
    assert_eq!(detail(&w, 1), "No room above");
    w.chest_at_mut(ABOVE).unwrap().slots[0].as_mut().unwrap().count -= 1;
    assert_eq!(detail(&w, 2), "Powered · output above");
    beat(&mut w, 4);
    assert_eq!(detail(&w, 3), "No room above", "a future stamp proves nothing");
    let now = 4 + works::WORKING_TICKS;
    let before = w.places.machines[&MILL].clone();
    let chest = w.chest_at(ABOVE).unwrap().clone();
    let stages = mill::STAGE_CALLS.with(|calls| calls.get());
    for at in [4, now, now + 12_000] {
        assert_eq!(detail(&w, at), "Resting · store full");
        assert!(stocked(&w, at));
    }
    assert_eq!(mill::STAGE_CALLS.with(|calls| calls.get()), stages);
    assert_eq!(w.places.machines[&MILL], before);
    assert_eq!(w.chest_at(ABOVE), Some(&chest));

    w.power_device_at_mut(LEVER).unwrap().on = false;
    assert_eq!(detail(&w, now), "No power");
    assert!(!stocked(&w, now));
    w.power_device_at_mut(LEVER).unwrap().on = true;
    w.chest_at_mut(ABOVE).unwrap().slots[8] = Some(ItemStack::new_block(block::DIRT, 1));
    assert_eq!(detail(&w, now), "No room above");
    assert!(!stocked(&w, now));
    w.chest_at_mut(ABOVE).unwrap().slots[8] = None;
    assert_eq!(detail(&w, now), "Powered · output above");
    beat(&mut w, now + 4);
    assert_eq!(w.places.machines[&MILL].last_output_tick, Some(now + 4));
}

#[test]
fn lost_bed_chest_or_record_never_looks_ready() {
    let mut w = mill_world(block::STONE_MILL);
    set(&mut w, BELOW, block::AIR);
    assert_eq!(detail(&w, 0), NEEDS_STONE);
    set(&mut w, BELOW, block::PURE_DEEPSLATE_HEALTHY);
    assert_eq!(detail(&w, 0), "Powered · output above");
    w.set_placed(8, 63, 8, true);
    assert_eq!(detail(&w, 0), NEEDS_STONE);
    w.set_placed(8, 63, 8, false);
    set(&mut w, ABOVE, block::HOPPER);
    w.insert_chest(ABOVE, filled(ChestTier::Wood, block::COBBLESTONE));
    assert_eq!(detail(&w, 0), NEEDS_ABOVE);
    set(&mut w, ABOVE, block::SATORI_CHEST);
    w.insert_chest(ABOVE, filled(ChestTier::Wood, block::COBBLESTONE));
    assert_eq!(detail(&w, 0), "Check output chest");
    w.insert_chest(ABOVE, ChestData::for_tier(ChestTier::Satori));
    w.places.machines.remove(&MILL);
    assert_eq!(detail(&w, 0), "Idle");
    set(&mut w, MILL, block::AIR);
    assert!(MillView::default().read(&w, MILL, false, 0).is_none());
}

#[test]
fn sawmill_needs_an_eligible_grove_and_room_for_the_whole_nearest_tree() {
    let mut w = mill_world(block::SAWMILL);
    let mut view = MillView::default();
    let read = |view: &mut MillView, w: &World, now| view.read(w, MILL, false, now).unwrap().detail;
    assert_eq!(read(&mut view, &w, 0), "Needs four trees of one kind");
    for x in [4, 6, 8, 10] {
        w.set_block(x, 63, 6, block::DIRT);
        w.set_block(x, 64, 6, block::sapling_block_for(WoodSpecies::Oak));
    }
    assert_eq!(
        read(&mut view, &w, 9),
        "Needs four trees of one kind",
        "bounded sampling"
    );
    assert_eq!(read(&mut view, &w, 10), "Waiting for a grown tree");
    w.set_block(8, 64, 6, block::OAK_LOG);
    w.set_block(8, 65, 6, block::OAK_LOG);
    assert_eq!(read(&mut view, &w, 20), "Powered · output below");
    beat(&mut w, 24);
    assert_eq!(
        read(&mut view, &w, 24),
        "Checking grove",
        "discard the felled tree immediately"
    );
    assert_eq!(read(&mut view, &w, 30), "Waiting for a grown tree");
    let now = 24 + works::WORKING_TICKS;
    w.set_block(8, 64, 6, block::OAK_LOG);
    w.set_block(8, 65, 6, block::OAK_LOG);
    let mut store = filled(ChestTier::Wood, block::SPRUCE_PLANKS);
    store.slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, 57));
    w.insert_chest(BELOW, store);
    let stages = mill::STAGE_CALLS.with(|calls| calls.get());
    assert_eq!(read(&mut view, &w, now), "Resting · well stocked");
    assert!(stocked(&w, now));
    assert_eq!(w.get_block(8, 64, 6), block::OAK_LOG);
    assert_eq!(w.places.machines[&MILL].last_output_tick, Some(24));
    assert_eq!(mill::STAGE_CALLS.with(|calls| calls.get()), stages);
    w.chest_at_mut(BELOW).unwrap().slots[1] = Some(ItemStack::new_block(block::DIRT, 64));
    assert_eq!(read(&mut view, &w, now), "No room for a whole tree");
    assert!(!stocked(&w, now));
    w.chest_at_mut(BELOW).unwrap().slots[0].as_mut().unwrap().count -= 1;
    assert_eq!(
        read(&mut view, &w, now),
        "Powered · output below",
        "eight spaces now available"
    );
    beat(&mut w, now + 4);
    let stack = w.chest_at(BELOW).unwrap().slots[0].as_ref().unwrap();
    assert_eq!((stack.item.as_block(), stack.count), (Some(block::OAK_PLANKS), 64));
    assert_eq!(w.places.machines[&MILL].last_output_tick, Some(now + 4));
}

#[test]
fn a_joined_label_reads_only_blocks_even_with_misleading_local_data() {
    let mut w = mill_world(block::STONE_MILL);
    let mut view = MillView::default();
    let joined = |view: &mut MillView, w: &World| view.read(w, MILL, true, 30).unwrap().detail;
    beat(&mut w, 4);
    w.insert_chest(ABOVE, filled(ChestTier::Wood, block::COBBLESTONE));
    assert_eq!(detail(&w, 4), "Resting · store full");
    assert_eq!(joined(&mut view, &w), "Check the chest above");
    w.power_device_at_mut(LEVER).unwrap().on = false;
    w.set_placed(8, 63, 8, true);
    w.places.machines.clear();
    w.insert_chest(ABOVE, ChestData::new());
    assert_eq!(joined(&mut view, &w), "Check the chest above");
    set(&mut w, ABOVE, block::AIR);
    assert_eq!(joined(&mut view, &w), NEEDS_ABOVE);
    set(&mut w, BELOW, block::DIRT);
    assert_eq!(joined(&mut view, &w), NEEDS_STONE);

    let mut w = mill_world(block::SAWMILL);
    set(&mut w, BELOW, block::HOPPER);
    assert_eq!(joined(&mut view, &w), NEEDS_BELOW);
    assert_eq!(detail(&w, 4), NEEDS_BELOW);
    set(&mut w, (8, 62, 8), block::COMMONS_SHELF);
    assert_eq!(joined(&mut view, &w), "Check the chest below");
    assert!(view.sample.is_none());
}

#[test]
fn only_the_authorised_window_establishes_store_room_for_a_joiner() {
    let mut w = mill_world(block::STONE_MILL);
    w.insert_chest(ABOVE, ChestData::new());
    let mut packet = ContainerOpenedPacket {
        cell: ABOVE.into(),
        kind: ContainerKind::Chest { tier: ChestTier::Wood },
        slots: ContainerRef::Chest(&filled(ChestTier::Wood, block::COBBLESTONE)).wire_slots(),
        furnace: None,
        refused: Some(crate::protocol::OpenRefusal::Protected),
        window_event: 1,
        plan_stops: [None; 2],
    };
    let registry = block::BlockRegistry::new();
    assert!(SharedContainer::from_opened(&packet, &registry).is_none());
    packet.refused = None;
    let mut mirror = SharedContainer::from_opened(&packet, &registry).unwrap();
    let ContainerData::Chest(store) = &mut mirror.contents else {
        panic!("expected chest")
    };
    assert_eq!(store_note(&w, ABOVE, store), Some("Stone Mill · store full"));
    store.slots[8] = Some(ItemStack::new_block(block::DIRT, 1));
    assert_eq!(
        store_note(&w, ABOVE, store),
        Some("Stone Mill · no room for cobblestone")
    );
    store.slots[8] = None;
    assert_eq!(store_note(&w, ABOVE, store), Some("Stone Mill · room for cobblestone"));
    set(&mut w, (8, 66, 8), block::SAWMILL);
    assert_eq!(store_note(&w, ABOVE, store), Some("Shared by Stone Mill and Sawmill"));
    set(&mut w, ABOVE, block::IRON_CHEST);
    assert_eq!(store_note(&w, ABOVE, store), None, "stale tier");
    set(&mut w, ABOVE, block::AIR);
    assert_eq!(store_note(&w, ABOVE, store), None, "removed");

    let w = &mut mill_world(block::SAWMILL);
    set(w, BELOW, block::HOPPER);
    let cell = (8, 62, 8);
    set(w, cell, block::COMMONS_SHELF);
    let mut shelf = filled(ChestTier::Shelf, block::OAK_PLANKS);
    assert_eq!(store_note(w, cell, &shelf), Some("Sawmill · store full"));
    shelf.slots[8] = None;
    assert_eq!(
        store_note(w, cell, &shelf),
        Some("Sawmill · one whole tree at a time")
    );
    set(w, BELOW, block::AIR);
    assert_eq!(store_note(w, cell, &shelf), None);
}

#[test]
fn words_fit_above_the_crosshair_clear_of_buttons_cutouts_and_other_seats() {
    for (w, h, scale, split) in [
        (800, 360, 3, false),
        (360, 640, 3, false),
        (580, 320, 3, false),
        (768, 576, 2, false),
        (768, 1024, 2, false),
        (1024, 768, 2, false),
        (640, 360, 1, true),
    ] {
        let ctx = egui::Context::default();
        let touch = !split;
        crate::egui_integration::configure_style_for(&ctx, touch);
        ctx.set_pixels_per_point(scale as f32);
        let mut viewport = ViewportRect::full(w * scale, h * scale);
        if split {
            viewport.width /= 2;
            viewport.height /= 2;
            viewport.x = viewport.width;
            viewport.y = viewport.height;
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32),
            )),
            safe_area_insets: touch.then_some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: 34.0,
                right: 0.0,
                top: 0.0,
                bottom: 24.0,
            })),
            ..Default::default()
        };
        for detail in [
            "Resting · well stocked",
            "Needs four trees of one kind",
            "Needs natural stone below",
        ] {
            let text = Reading {
                name: "Stone Mill",
                detail,
            };
            let mut rect = egui::Rect::NOTHING;
            let output = ctx.run_ui(input.clone(), |ui| {
                let safe = crate::craft_ui::viewport_points(ui.ctx(), &viewport);
                let centre_y = (viewport.y as f32 + viewport.height as f32 * 0.5) / scale as f32;
                rect = text.paint(ui.ctx(), safe, centre_y, 0, touch);
                assert!(safe.contains_rect(rect), "{rect:?} at {safe:?}");
                assert!(rect.bottom() <= centre_y - 20.0);
                if touch {
                    for (kind, b) in crate::touch_input::layout_buttons(safe.width(), safe.height(), 1.0) {
                        let button = egui::Rect::from_min_max(egui::pos2(b.x0, b.y0), egui::pos2(b.x1, b.y1));
                        assert!(
                            !rect.intersects(button.translate(safe.min.to_vec2())),
                            "{kind:?} at {safe:?}"
                        );
                    }
                    let map = crate::touch_input::minimap_rect(safe.width(), safe.height());
                    assert!(!rect.intersects(map.translate(safe.min.to_vec2())));
                }
            });
            let expected = format!("Stone Mill\n{detail}");
            assert!(
                output.shapes.iter().any(|s| {
                    let egui::Shape::Text(t) = &s.shape else { return false };
                    let bounds = t.galley.rect.translate(t.pos.to_vec2());
                    t.galley.text() == expected && rect.contains_rect(bounds) && s.clip_rect.contains_rect(bounds)
                }),
                "legible words at {w} × {h}"
            );
        }
    }
}
