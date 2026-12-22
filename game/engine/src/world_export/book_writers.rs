//! Tier 3 books — an export and an import carry no writer: who wrote a book (`BookData.writer`) and who
//! wrote a sign (`WorldSave::sign_writers`) are persona keys, and a world handed to someone else names
//! nobody (as it carries no block authors). A book or sign whose writer is washed reads as another
//! player's words (`writing::Reader`): a reader whose chat is off does not see it, and nobody may write
//! on in a washed book. An export keeps the game's own signs marked as `Writer::Game`. External file
//! imports clear every sign mark before this walk. Only a local Trials layout can restore that mark.
//!
//! The walk destructures [`WorldSave`] and [`PlayerSaveData`] exhaustively (no `..`), as the never-item
//! scrub (`works::scrub`) does: a field added later fails to compile here until it says whether it can
//! hold an item stack.

use crate::chest::ChestData;
use crate::item::{Item, ItemStack};
use crate::save::{PlayerSaveData, SavedSlot, SavedTamedPet, SavedTamedPetData, WorldSave};
use crate::saved_item_slot::SavedItemSlot;

/// What the walk does to each book it finds; returns 1 when it changed one.
type BookFn = fn(&mut crate::book::BookData) -> u32;

fn wash_book(b: &mut crate::book::BookData) -> u32 {
    u32::from(b.writer.take().is_some())
}

/// A book whose words name no writer becomes a blank Book and Quill (the web share, below).
#[cfg(any(test, target_arch = "wasm32"))]
fn strip_unrecorded_book(b: &mut crate::book::BookData) -> u32 {
    let has_words = !b.is_blank() || b.title.is_some();
    if b.writer.is_none() && has_words {
        *b = crate::book::BookData::blank();
        1
    } else {
        0
    }
}

fn wash_stack(f: BookFn, slot: &mut Option<ItemStack>) -> u32 {
    match slot {
        Some(ItemStack { item: Item::Book(b), .. }) => f(b),
        _ => 0,
    }
}

fn wash_stacks(f: BookFn, slots: &mut [Option<ItemStack>]) -> u32 {
    slots.iter_mut().map(|s| wash_stack(f, s)).sum()
}

fn three(b: BookFn, f: &mut Option<ItemStack>, g: &mut Option<ItemStack>, h: &mut Option<ItemStack>) -> u32 {
    wash_stack(b, f) + wash_stack(b, g) + wash_stack(b, h)
}

fn wash_chest(f: BookFn, chest: &mut ChestData) -> u32 {
    wash_stacks(f, &mut chest.slots)
}

fn wash_saved(f: BookFn, slot: &mut SavedSlot) -> u32 {
    match slot {
        SavedSlot::Book { data } => f(data),
        SavedSlot::Empty
        | SavedSlot::Block { .. }
        | SavedSlot::Tool { .. }
        | SavedSlot::Material { .. }
        | SavedSlot::Plan { .. }
        | SavedSlot::Armour { .. } => 0,
    }
}

fn wash_item_slot(f: BookFn, slot: &mut SavedItemSlot) -> u32 {
    match slot {
        SavedItemSlot::Saved(saved) => wash_saved(f, saved),
        SavedItemSlot::Plan { .. } => 0,
    }
}

fn wash_pet(f: BookFn, pet: &mut SavedTamedPet) -> u32 {
    match &mut pet.data {
        SavedTamedPetData::Steed2 { pack, .. } => pack.as_mut().map_or(0, |c| wash_chest(f, c)),
        SavedTamedPetData::Steed3 { pack, .. } => pack.as_mut().map_or(0, |slots| slots.iter_mut().map(|s| wash_item_slot(f, s)).sum()),
        SavedTamedPetData::Wolf(_)
        | SavedTamedPetData::Nostrich(_)
        | SavedTamedPetData::Companion { .. }
        | SavedTamedPetData::Companion2 { .. }
        | SavedTamedPetData::Authored { .. }
        | SavedTamedPetData::Blimp { .. }
        | SavedTamedPetData::Steed { .. } => 0,
    }
}

fn wash_player(f: BookFn, player: &mut PlayerSaveData) -> u32 {
    let PlayerSaveData {
        inventory,
        tamed_pets,
        x: _, y: _, z: _, yaw: _, pitch: _, health: _, hotbar_slot: _, spawn_pos: _, hunger: _,
        reputation: _, armour_slots: _, kill_counter: _, bounties_claimed: _,
    } = player;
    inventory.iter_mut().map(|s| wash_saved(f, s)).sum::<u32>() + tamed_pets.iter_mut().map(|p| wash_pet(f, p)).sum::<u32>()
}

/// Take every writer out of `save`: each book's, and each sign's but the game's. Returns how many.
pub(crate) fn wash_writers(save: &mut WorldSave) -> u32 {
    let before = save.sign_writers.len();
    save.sign_writers.retain(|w| w.writer == crate::writing::Writer::Game);
    (before - save.sign_writers.len()) as u32 + walk_books(save, wash_book)
}

/// A world from outside this machine (a file import, a live handover's checkpoint) keeps a sign's
/// "the game's" mark only where the sign's words are words this build writes itself
/// (`writing::is_game_sign_text`); every other writer row goes, so those words are not on record
/// and a reader whose chat is off or limited does not see them (the 2026-12 security review). The
/// trial island writes its own signs again from its local layout on each visit. Returns how many
/// rows went.
pub(crate) fn keep_vouched_game_marks(save: &mut WorldSave) -> usize {
    let vouched: std::collections::HashSet<(i32, i32, i32)> = save
        .signs
        .iter()
        .filter(|s| crate::writing::is_game_sign_text(&s.data.text))
        .map(|s| (s.x, s.y, s.z))
        .collect();
    let before = save.sign_writers.len();
    save.sign_writers
        .retain(|w| w.writer == crate::writing::Writer::Game && vouched.contains(&(w.x, w.y, w.z)));
    before - save.sign_writers.len()
}

/// Tier 3 books, review finding 3 — the web build's share (a backup download, a profile bundle): its
/// writing was done with no persona, so no writer is on record and nobody could judge it. A shared world
/// carries none of it: every sign but the game's loses its words, and every book whose words name no
/// writer becomes a blank Book and Quill. Returns how many were emptied.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn strip_unrecorded_writing(save: &mut WorldSave) -> u32 {
    let game: std::collections::HashSet<(i32, i32, i32)> = save
        .sign_writers
        .iter()
        .filter(|w| w.writer == crate::writing::Writer::Game)
        .map(|w| (w.x, w.y, w.z))
        .collect();
    let mut n = 0;
    for s in save.signs.iter_mut() {
        if !game.contains(&(s.x, s.y, s.z)) && !s.data.text.is_empty() {
            s.data.text.clear();
            n += 1;
        }
    }
    n + walk_books(save, strip_unrecorded_book)
}

/// Apply `f` to every book `save` holds (each item stack a world can carry), counting the changes.
fn walk_books(save: &mut WorldSave, f: BookFn) -> u32 {
    let WorldSave {
        inventory, players, player_offhands, furnaces, vendors, chests, auctions, construction_anchors, carts,
        graves, power_devices, item_frames, composters, dispensers, saved_mobs, sign_writers: _,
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
        places: _, plan_keep: _, plan_makers: _, plan_marks: _, gates: _, works: _, library_shelves: _, crop_clocks: _,
    } = save;

    let mut n = inventory.iter_mut().map(|s| wash_saved(f, s)).sum::<u32>();
    n += players.iter_mut().map(|p| wash_player(f, p)).sum::<u32>();
    n += player_offhands.as_mut().map_or(0, |slots| slots.iter_mut().map(|s| wash_saved(f, s)).sum());
    n += furnaces.iter_mut().map(|d| three(f, &mut d.data.input, &mut d.data.fuel, &mut d.data.output)).sum::<u32>();
    n += vendors.iter_mut().map(|v| wash_stack(f, &mut v.data.slot) + wash_stack(f, &mut v.data.barter_request)).sum::<u32>();
    n += chests.iter_mut().map(|c| wash_chest(f, &mut c.data)).sum::<u32>();
    n += auctions.iter_mut().map(|a| wash_stack(f, &mut a.data.lot)).sum::<u32>();
    for a in construction_anchors.iter_mut() {
        for s in a.data.locked_materials.iter_mut() {
            if let Item::Book(b) = &mut s.item {
                n += f(b);
            }
        }
    }
    n += carts.iter_mut().map(|c| wash_chest(f, &mut c.data.cargo)).sum::<u32>();
    n += graves.iter_mut().map(|g| wash_stacks(f, &mut g.data.slots)).sum::<u32>();
    n += power_devices
        .iter_mut()
        .map(|d| d.data.fuel.as_mut().map_or(0, |u| three(f, &mut u.input, &mut u.fuel, &mut u.output)))
        .sum::<u32>();
    n += item_frames.iter_mut().map(|d| wash_stack(f, &mut d.data.item)).sum::<u32>();
    n += composters.iter_mut().map(|c| three(f, &mut c.data.input, &mut c.data.fuel, &mut c.data.output)).sum::<u32>();
    n += dispensers.iter_mut().map(|d| wash_chest(f, &mut d.data.chest)).sum::<u32>();
    n += saved_mobs.iter_mut().map(|p| wash_pet(f, p)).sum::<u32>();
    n
}

/// Whether `save` names any writer (a book's, or a sign's but the game's): a live handover's checkpoint
/// must name none (review finding 5).
pub(crate) fn names_a_writer(save: &WorldSave) -> bool {
    if save.sign_writers.iter().any(|w| w.writer != crate::writing::Writer::Game) {
        return true;
    }
    // The walk is the one place that knows where a world keeps item stacks; it runs on a copy.
    let Ok(mut copy) = bincode::serialize(save).and_then(|b| bincode::deserialize::<WorldSave>(&b)) else { return true };
    walk_books(&mut copy, wash_book) > 0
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
        chest.slots[0] = Some(ItemStack { item: Item::Book(Box::new(book)), count: 1 });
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

    /// Review finding 3 — the web share carries no words whose writer is not on record.
    #[test]
    fn a_web_share_keeps_the_games_signs_and_no_unrecorded_writing() {
        let mut save = crate::save::minimal_world_save_for_tests(1);
        let mut sign = crate::sign::SignData::new();
        sign.set_text("written in the browser");
        let mut game = crate::sign::SignData::new();
        game.set_text("Trial: jump!");
        save.signs = vec![
            crate::save::SavedSign { x: 1, y: 1, z: 1, data: sign },
            crate::save::SavedSign { x: 2, y: 2, z: 2, data: game },
        ];
        save.sign_writers = vec![SavedSignWriter { x: 2, y: 2, z: 2, writer: Writer::Game }];
        let mut book = BookData::blank();
        book.write_page(0, "anonymous", None).unwrap();
        save.inventory = vec![SavedSlot::Book { data: book }];
        assert_eq!(strip_unrecorded_writing(&mut save), 2);
        assert_eq!(save.signs[0].data.text, "", "the browser's sign is emptied");
        assert_eq!(save.signs[1].data.text, "Trial: jump!", "the game's sign stays");
        assert_eq!(save.inventory[0], SavedSlot::Book { data: BookData::blank() });
    }

    /// Review finding 5 — the check a handover's checkpoint must pass.
    #[test]
    fn a_save_that_names_a_writer_is_seen() {
        let mut save = crate::save::minimal_world_save_for_tests(1);
        assert!(!names_a_writer(&save));
        save.sign_writers = vec![SavedSignWriter { x: 2, y: 2, z: 2, writer: Writer::Game }];
        assert!(!names_a_writer(&save), "the game's mark names nobody");
        save.sign_writers.push(SavedSignWriter { x: 3, y: 2, z: 2, writer: Writer::Persona([6; 32]) });
        assert!(names_a_writer(&save));
        wash_writers(&mut save);
        assert!(!names_a_writer(&save));
    }
}
