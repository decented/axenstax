//! Tier 3 S9-1 fix round (the independent diff review) — the one scrub of never-item stacks (`super::never_an_item`:
//! the Work Plaque and the Ribbon) from everything a save stores. No path makes either an item (the wire decoder
//! `inventory::item_from_ref` refuses both ids), so a stack of either can only come from a build before the fix or
//! a hand-made file; wherever stored items are restored it is dropped: the one `world.dat` decoder every load and
//! archive import uses (`save::read_world_save_reporting`), the handover receiver's one transform
//! (`handover::checkpoint::import`), the export scrub (`world_export::scrub_for_export`), and a saved slot's
//! conversion (`save::stack_from_saved`, for sidecars and steed cargo). A dispenser drops one it meets
//! ([`scrub_stacks`] in `dispenser::tick_dispensers`) rather than eject it.
//!
//! The walk destructures [`WorldSave`] and [`PlayerSaveData`] exhaustively (no `..`), as the Plan author preflight
//! (`world_export::plan_authors`) does: a field added later fails to compile here until it says whether it can
//! hold an item stack.

use crate::chest::ChestData;
use crate::item::{Item, ItemStack};
use crate::save::{PlayerSaveData, SavedSlot, SavedTamedPet, SavedTamedPetData, WorldSave};
use crate::saved_item_slot::SavedItemSlot;

/// True for a stack of a block that is never an item.
pub fn is_never_stack(stack: &ItemStack) -> bool {
    matches!(stack.item, Item::Block(b) if super::never_an_item(b))
}

/// Empty `slot` if it holds a never-item stack; the slots cleared (0 or 1). Counted by slot, never by units,
/// so a zero-count stack is a removal too (S9-1 recheck): a caller that writes the scrubbed save when anything
/// was removed writes it.
pub fn scrub_stack(slot: &mut Option<ItemStack>) -> u32 {
    match slot {
        Some(s) if is_never_stack(s) => {
            *slot = None;
            1
        }
        _ => 0,
    }
}

/// Is a saved slot a never-item block (the sidecar and joiner-save readers drop one, S9-1 recheck)?
pub fn is_never_saved(slot: &SavedSlot) -> bool {
    matches!(slot, SavedSlot::Block { block_id, .. } if super::never_an_item(*block_id))
}

/// [`is_never_saved`] for an item slot (a marker stands for a Plan, never a block).
pub fn is_never_item_slot(slot: &SavedItemSlot) -> bool {
    matches!(slot, SavedItemSlot::Saved(saved) if is_never_saved(saved))
}

/// A vendor's offer with a never item on either side (the goods or the request) is dropped whole: the goods,
/// the request and the stock (S9-1 recheck: clearing the request alone would hand the goods out for nothing).
fn scrub_vendor(v: &mut crate::vendor::VendorData) -> u32 {
    let n = [&v.slot, &v.barter_request].into_iter().flatten().filter(|s| is_never_stack(s)).count() as u32;
    if n > 0 {
        v.slot = None;
        v.barter_request = None;
        v.stock = 0;
    }
    n
}

/// [`scrub_stack`] over every slot of a list.
pub fn scrub_stacks(slots: &mut [Option<ItemStack>]) -> u32 {
    slots.iter_mut().map(scrub_stack).sum()
}

fn three(f: &mut Option<ItemStack>, g: &mut Option<ItemStack>, h: &mut Option<ItemStack>) -> u32 {
    scrub_stack(f) + scrub_stack(g) + scrub_stack(h)
}

fn scrub_chest(chest: &mut ChestData) -> u32 {
    scrub_stacks(&mut chest.slots)
}

/// A saved slot holding a never-item block becomes `Empty`; the slots cleared.
fn scrub_saved(slot: &mut SavedSlot) -> u32 {
    match slot {
        SavedSlot::Block { block_id, .. } if super::never_an_item(*block_id) => {
            *slot = SavedSlot::Empty;
            1
        }
        SavedSlot::Empty
        | SavedSlot::Block { .. }
        | SavedSlot::Tool { .. }
        | SavedSlot::Material { .. }
        | SavedSlot::Plan { .. }
        | SavedSlot::Armour { .. }
        | SavedSlot::Book { .. } => 0,
    }
}

fn scrub_item_slot(slot: &mut SavedItemSlot) -> u32 {
    match slot {
        SavedItemSlot::Saved(saved) => scrub_saved(saved),
        // A marker stands for a Plan, never a block.
        SavedItemSlot::Plan { .. } => 0,
    }
}

/// A saved pet: only the steeds carry a cargo pack.
fn scrub_pet(pet: &mut SavedTamedPet) -> u32 {
    match &mut pet.data {
        SavedTamedPetData::Steed2 { pack, .. } => pack.as_mut().map_or(0, scrub_chest),
        SavedTamedPetData::Steed3 { pack, .. } => pack.as_mut().map_or(0, |slots| slots.iter_mut().map(scrub_item_slot).sum()),
        SavedTamedPetData::Wolf(_)
        | SavedTamedPetData::Nostrich(_)
        | SavedTamedPetData::Companion { .. }
        | SavedTamedPetData::Companion2 { .. }
        | SavedTamedPetData::Authored { .. }
        | SavedTamedPetData::Blimp { .. }
        | SavedTamedPetData::Steed { .. } => 0,
    }
}

fn scrub_player(player: &mut PlayerSaveData) -> u32 {
    let PlayerSaveData {
        inventory,
        tamed_pets,
        // No item stack below: a position, health and hunger numbers, a spawn point, village reputation, armour
        // (a slot, a material and a durability), kill and bounty counters.
        x: _, y: _, z: _, yaw: _, pitch: _, health: _, hotbar_slot: _, spawn_pos: _, hunger: _,
        reputation: _, armour_slots: _, kill_counter: _, bounties_claimed: _,
    } = player;
    inventory.iter_mut().map(scrub_saved).sum::<u32>() + tamed_pets.iter_mut().map(scrub_pet).sum::<u32>()
}

/// Drop every never-item stack `save` stores; the slots cleared (logged when any).
pub(crate) fn scrub_save(save: &mut WorldSave) -> u32 {
    let WorldSave {
        // Item stacks, one holder at a time.
        inventory, players, player_offhands, furnaces, vendors, chests, auctions, construction_anchors, carts,
        graves, power_devices, item_frames, composters, dispensers, saved_mobs,
        // No block item stack below. `campfires` and `drying_racks` hold materials and log species; Latent
        // Prints, plaques and wall blueprints hold Plans, whose cells are not items (a Plan's never-item cells are
        // skipped by the stamp, the quote and the commission, and stripped by a Plan file's admission and export);
        // the rest hold numbers, names, positions and hashes, as `world_export::plan_authors` lists them.
        seed: _, player_x: _, player_y: _, player_z: _, player_health: _, hotbar_slot: _,
        campfires: _, drying_racks: _, hives: _, tip_jars: _, plots: _, market_hubs: _, latent_prints: _,
        architect_plaques: _, face_blueprints: _,
        village_anchors: _, populated_villages: _, village_bells: _, village_treasuries: _,
        active_raids: _, raid_scheduler: _, raid_kills: _, brigand_hideouts: _, bounties: _,
        bounty_next_id: _, bounty_last_refresh_tick: _, face_overlays: _, face_blueprint_blanks: _,
        workshop: _, waypoints: _, block_meta: _, signs: _, locked_slots: _, hostile_acts: _,
        rigs: _, exhibits: _, satoshi: _, rig_clips: _,
        // A bound personal snapshot is opaque bytes; its bag goes through `save::stack_from_saved` when read.
        local_personal: _,
        quest_world: _, worldgen_version: _, authority_clock: _, weather_clear_until: _,
        block_authors: _, region_use: _, plan_builds: _, plot_succession: _, site_boards: _,
        places: _, plan_keep: _, plan_makers: _, plan_marks: _, gates: _,
        // Field 69 holds Work rows, no item stack.
        works: _,
        // Field 70 holds sign writers, no item stack.
        sign_writers: _,
        // Field 71 names Plan bodies in the keep, no item stack.
        library_shelves: _,
        // Field 72 holds only positions and growth timing.
        crop_clocks: _,
    } = save;

    let mut n = inventory.iter_mut().map(scrub_saved).sum::<u32>();
    n += players.iter_mut().map(scrub_player).sum::<u32>();
    n += player_offhands.as_mut().map_or(0, |slots| slots.iter_mut().map(scrub_saved).sum());
    n += furnaces.iter_mut().map(|f| three(&mut f.data.input, &mut f.data.fuel, &mut f.data.output)).sum::<u32>();
    n += vendors.iter_mut().map(|v| scrub_vendor(&mut v.data)).sum::<u32>();
    n += chests.iter_mut().map(|c| scrub_chest(&mut c.data)).sum::<u32>();
    n += auctions.iter_mut().map(|a| scrub_stack(&mut a.data.lot)).sum::<u32>();
    for a in construction_anchors.iter_mut() {
        let before = a.data.locked_materials.len();
        a.data.locked_materials.retain(|s| !is_never_stack(s));
        n += (before - a.data.locked_materials.len()) as u32;
    }
    n += carts.iter_mut().map(|c| scrub_chest(&mut c.data.cargo)).sum::<u32>();
    n += graves.iter_mut().map(|g| scrub_stacks(&mut g.data.slots)).sum::<u32>();
    n += power_devices
        .iter_mut()
        .map(|d| d.data.fuel.as_mut().map_or(0, |f| three(&mut f.input, &mut f.fuel, &mut f.output)))
        .sum::<u32>();
    n += item_frames.iter_mut().map(|f| scrub_stack(&mut f.data.item)).sum::<u32>();
    n += composters.iter_mut().map(|c| three(&mut c.data.input, &mut c.data.fuel, &mut c.data.output)).sum::<u32>();
    n += dispensers.iter_mut().map(|d| scrub_chest(&mut d.data.chest)).sum::<u32>();
    n += saved_mobs.iter_mut().map(scrub_pet).sum::<u32>();
    if n > 0 {
        log::warn!("works: dropped {n} never-item stacks (Work Plaque or Ribbon) a save held");
    }
    n
}

/// Leave out a Plan's never-item cells (a Plan file's admission and export, as capture leaves them out); true when
/// any was there.
pub fn strip_cells(cells: &mut Vec<crate::plan::CapturedCell>) -> bool {
    let before = cells.len();
    cells.retain(|c| !super::never_an_item(c.block_id));
    cells.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{OAK_PLANKS, RIBBON, WORK_PLAQUE};
    use crate::save::SavedVendor;
    use crate::vendor::{VendorData, VendorMode};

    fn vendor(slot: ItemStack, request: Option<ItemStack>) -> SavedVendor {
        let data = VendorData {
            mode: Some(VendorMode::Barter),
            slot: Some(slot),
            barter_request: request,
            stock: 5,
            lot_size: 1,
            ..Default::default()
        };
        SavedVendor { x: 1, y: 64, z: 1, data }
    }

    /// S9-1 recheck (Major) — a vendor offering planks for a Ribbon (only the dev build before the fix
    /// could save one): clearing the request alone would leave the planks free for the taking. Either side of
    /// an offer being a never item drops the whole offer, so after a load nothing is handed out.
    #[test]
    fn a_barter_offer_with_a_never_item_on_either_side_is_dropped_whole() {
        let mut save = crate::save::minimal_world_save_for_tests(7);
        save.vendors.push(vendor(ItemStack::new_block(OAK_PLANKS, 1), Some(ItemStack::new_block(RIBBON, 1))));
        save.vendors.push(vendor(ItemStack::new_block(WORK_PLAQUE, 1), Some(ItemStack::new_block(OAK_PLANKS, 1))));
        save.vendors.push(vendor(ItemStack::new_block(OAK_PLANKS, 1), Some(ItemStack::new_block(crate::block::STONE, 1))));
        let bytes = crate::save_format::encode_world_save(&save).unwrap();
        let back = crate::save::read_world_save(&bytes).expect("reads");
        let policy = crate::economy::ServerSatsPolicy::default();
        let mut buyer = crate::inventory::Inventory::new();
        buyer.set_slot(0, Some(ItemStack::new_block(crate::block::STONE, 4)));
        for v in &back.vendors[..2] {
            assert_eq!((&v.data.slot, &v.data.barter_request, v.data.stock), (&None, &None, 0), "the offer is gone");
            assert!(crate::vendor::try_buy(&v.data, VendorMode::Barter, &policy, false, &buyer).is_err(), "nothing is handed out");
        }
        let kept = &back.vendors[2].data;
        assert_eq!((kept.slot.as_ref().map(|s| s.count), kept.stock), (Some(1), 5), "an ordinary offer stays");
        assert!(crate::vendor::try_buy(kept, VendorMode::Barter, &policy, false, &buyer).is_ok(), "and still trades");
    }

    /// S9-1 recheck (Minor) — a zero-count never-item stack is a removal too: the scrub counts what it
    /// cleared by slot, so a receiver that writes the scrubbed save when anything was removed writes it here.
    #[test]
    fn a_zero_count_never_item_stack_counts_as_a_removal() {
        let mut save = crate::save::minimal_world_save_for_tests(7);
        let mut chest = ChestData::new();
        chest.slots[0] = Some(ItemStack { item: Item::Block(RIBBON), count: 0 });
        save.chests.push(crate::save::SavedChest { x: 1, y: 64, z: 1, data: chest });
        assert_eq!(scrub_save(&mut save), 1, "one slot cleared");
        assert!(save.chests[0].data.slots[0].is_none());
    }
}
