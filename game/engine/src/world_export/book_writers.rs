//! Tier 3 books — an export and an import carry no writer: who wrote a book (`BookData.writer`) and who
//! wrote a sign (`WorldSave::sign_writers`) are persona keys, and a world handed to someone else names
//! nobody (as it carries no block authors). A book or sign whose writer is washed reads as another
//! player's words (`writing::Reader`): a reader whose chat is off does not see it, and nobody may write
//! on in a washed book. The game's own signs (`Writer::Game`) keep their mark. An import washes too, so a
//! hand-made file cannot name the importer as the writer of words it brings.
//!
//! The walk destructures [`WorldSave`] and [`PlayerSaveData`] exhaustively (no `..`), as the never-item
//! scrub (`works::scrub`) does: a field added later fails to compile here until it says whether it can
//! hold an item stack.

use crate::chest::ChestData;
use crate::item::{Item, ItemStack};
use crate::save::{PlayerSaveData, SavedSlot, SavedTamedPet, SavedTamedPetData, WorldSave};
use crate::saved_item_slot::SavedItemSlot;

fn wash_book(b: &mut crate::book::BookData) -> u32 {
    u32::from(b.writer.take().is_some())
}

fn wash_stack(slot: &mut Option<ItemStack>) -> u32 {
    match slot {
        Some(ItemStack { item: Item::Book(b), .. }) => wash_book(b),
        _ => 0,
    }
}

fn wash_stacks(slots: &mut [Option<ItemStack>]) -> u32 {
    slots.iter_mut().map(wash_stack).sum()
}

fn three(f: &mut Option<ItemStack>, g: &mut Option<ItemStack>, h: &mut Option<ItemStack>) -> u32 {
    wash_stack(f) + wash_stack(g) + wash_stack(h)
}

fn wash_chest(chest: &mut ChestData) -> u32 {
    wash_stacks(&mut chest.slots)
}

fn wash_saved(slot: &mut SavedSlot) -> u32 {
    match slot {
        SavedSlot::Book { data } => wash_book(data),
        SavedSlot::Empty
        | SavedSlot::Block { .. }
        | SavedSlot::Tool { .. }
        | SavedSlot::Material { .. }
        | SavedSlot::Plan { .. }
        | SavedSlot::Armour { .. } => 0,
    }
}

fn wash_item_slot(slot: &mut SavedItemSlot) -> u32 {
    match slot {
        SavedItemSlot::Saved(saved) => wash_saved(saved),
        SavedItemSlot::Plan { .. } => 0,
    }
}

fn wash_pet(pet: &mut SavedTamedPet) -> u32 {
    match &mut pet.data {
        SavedTamedPetData::Steed2 { pack, .. } => pack.as_mut().map_or(0, wash_chest),
        SavedTamedPetData::Steed3 { pack, .. } => pack.as_mut().map_or(0, |slots| slots.iter_mut().map(wash_item_slot).sum()),
        SavedTamedPetData::Wolf(_)
        | SavedTamedPetData::Nostrich(_)
        | SavedTamedPetData::Companion { .. }
        | SavedTamedPetData::Companion2 { .. }
        | SavedTamedPetData::Authored { .. }
        | SavedTamedPetData::Blimp { .. }
        | SavedTamedPetData::Steed { .. } => 0,
    }
}

fn wash_player(player: &mut PlayerSaveData) -> u32 {
    let PlayerSaveData {
        inventory,
        tamed_pets,
        x: _, y: _, z: _, yaw: _, pitch: _, health: _, hotbar_slot: _, spawn_pos: _, hunger: _,
        reputation: _, armour_slots: _, kill_counter: _, bounties_claimed: _,
    } = player;
    inventory.iter_mut().map(wash_saved).sum::<u32>() + tamed_pets.iter_mut().map(wash_pet).sum::<u32>()
}

/// Take every writer out of `save`: each book's, and each sign's but the game's. Returns how many.
pub(crate) fn wash_writers(save: &mut WorldSave) -> u32 {
    let WorldSave {
        inventory, players, player_offhands, furnaces, vendors, chests, auctions, construction_anchors, carts,
        graves, power_devices, item_frames, composters, dispensers, saved_mobs, sign_writers,
        // No item stack below (as `works::scrub::scrub_save` lists them).
        seed: _, player_x: _, player_y: _, player_z: _, player_health: _, hotbar_slot: _,
        campfires: _, drying_racks: _, hives: _, tip_jars: _, plots: _, market_hubs: _, latent_prints: _,
        architect_plaques: _, face_blueprints: _,
        village_anchors: _, populated_villages: _, village_bells: _, village_treasuries: _,
        active_raids: _, raid_scheduler: _, raid_kills: _, brigand_hideouts: _, bounties: _,
        bounty_next_id: _, bounty_last_refresh_tick: _, face_overlays: _, face_blueprint_blanks: _,
        workshop: _, waypoints: _, block_meta: _, signs: _, locked_slots: _, hostile_acts: _,
        rigs: _, exhibits: _, satoshi: _, rig_clips: _, local_personal: _,
        quest_world: _, worldgen_version: _, authority_clock: _, weather_clear_until: _,
        block_authors: _, region_use: _, plan_builds: _, plot_succession: _, site_boards: _,
        places: _, plan_keep: _, plan_makers: _, plan_marks: _, gates: _, works: _,
    } = save;

    let before = sign_writers.len();
    sign_writers.retain(|w| w.writer == crate::writing::Writer::Game);
    let mut n = (before - sign_writers.len()) as u32;
    n += inventory.iter_mut().map(wash_saved).sum::<u32>();
    n += players.iter_mut().map(wash_player).sum::<u32>();
    n += player_offhands.as_mut().map_or(0, |slots| slots.iter_mut().map(wash_saved).sum());
    n += furnaces.iter_mut().map(|f| three(&mut f.data.input, &mut f.data.fuel, &mut f.data.output)).sum::<u32>();
    n += vendors.iter_mut().map(|v| wash_stack(&mut v.data.slot) + wash_stack(&mut v.data.barter_request)).sum::<u32>();
    n += chests.iter_mut().map(|c| wash_chest(&mut c.data)).sum::<u32>();
    n += auctions.iter_mut().map(|a| wash_stack(&mut a.data.lot)).sum::<u32>();
    for a in construction_anchors.iter_mut() {
        for s in a.data.locked_materials.iter_mut() {
            if let Item::Book(b) = &mut s.item {
                n += wash_book(b);
            }
        }
    }
    n += carts.iter_mut().map(|c| wash_chest(&mut c.data.cargo)).sum::<u32>();
    n += graves.iter_mut().map(|g| wash_stacks(&mut g.data.slots)).sum::<u32>();
    n += power_devices
        .iter_mut()
        .map(|d| d.data.fuel.as_mut().map_or(0, |f| three(&mut f.input, &mut f.fuel, &mut f.output)))
        .sum::<u32>();
    n += item_frames.iter_mut().map(|f| wash_stack(&mut f.data.item)).sum::<u32>();
    n += composters.iter_mut().map(|c| three(&mut c.data.input, &mut c.data.fuel, &mut c.data.output)).sum::<u32>();
    n += dispensers.iter_mut().map(|d| wash_chest(&mut d.data.chest)).sum::<u32>();
    n += saved_mobs.iter_mut().map(wash_pet).sum::<u32>();
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::BookData;
    use crate::save::SavedSignWriter;
    use crate::writing::Writer;

    #[test]
    fn an_export_names_no_writer_but_keeps_the_games_signs() {
        let mut save = crate::save::minimal_world_save_for_tests(1);
        let mut book = BookData::blank();
        book.write_page(0, "mine", Some(&[6; 32])).unwrap();
        save.inventory = vec![SavedSlot::Book { data: book.clone() }];
        let mut chest = ChestData::new();
        chest.slots[0] = Some(ItemStack { item: Item::Book(book), count: 1 });
        save.chests = vec![crate::save::SavedChest { x: 0, y: 0, z: 0, data: chest }];
        save.sign_writers = vec![
            SavedSignWriter { x: 1, y: 1, z: 1, writer: Writer::Persona([6; 32]) },
            SavedSignWriter { x: 2, y: 2, z: 2, writer: Writer::Game },
        ];
        assert_eq!(wash_writers(&mut save), 3);
        let SavedSlot::Book { data } = &save.inventory[0] else { panic!("a book") };
        assert_eq!(data.writer, None);
        assert_eq!(data.page(0), "mine", "the words stay");
        let Some(ItemStack { item: Item::Book(b), .. }) = &save.chests[0].data.slots[0] else { panic!("a book") };
        assert_eq!(b.writer, None);
        assert_eq!(save.sign_writers, vec![SavedSignWriter { x: 2, y: 2, z: 2, writer: Writer::Game }]);
    }
}
