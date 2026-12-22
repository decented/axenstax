//! The Plan author preflight (Spec "Between Worlds and Safeguarding" §1 item 2).
//!
//! A Plan's content hash covers its `author_npub` (B10), so an export cannot
//! rewrite the field. Instead an export is REFUSED when any Plan the save holds,
//! or any link of any derivation chain, names an author. Production never writes
//! one (`no_production_plan_has_an_author` pins it), so ordinary play never meets
//! the refusal; it exists so a hand-made or future save cannot leak a key.
//!
//! The walk destructures [`WorldSave`] and [`PlayerSaveData`] exhaustively (no
//! `..`), as `WorldSave::sort_unordered_rows` does: a field added later fails to
//! compile here until it says whether it can hold a Plan.

use crate::chest::ChestData;
use crate::item::{Item, ItemStack};
use crate::plan::{DerivationLink, PlanData};
use crate::save::{PlayerSaveData, SavedSlot, SavedTamedPet, SavedTamedPetData, WorldSave};
use crate::saved_item_slot::SavedItemSlot;

fn link_names_an_author(link: &DerivationLink) -> bool {
    !link.author_npub.is_empty()
}

fn plan_names_an_author(plan: &PlanData) -> bool {
    !plan.author_npub.is_empty() || plan.derivation_chain.iter().any(link_names_an_author)
}

/// One item stack. Only `Item::Plan` can hold a Plan; the match is exhaustive so
/// a new item kind has to say whether it can.
fn item_names_an_author(item: &Item) -> bool {
    match item {
        Item::Plan(plan) => plan_names_an_author(plan),
        Item::Block(_) | Item::Tool(_) | Item::Material(_) | Item::Armour(_) | Item::Book(_) => false,
    }
}

fn stack_names_an_author(stack: &Option<ItemStack>) -> bool {
    stack.as_ref().is_some_and(|s| item_names_an_author(&s.item))
}

/// Every slot of a saved list. A grave holds 37 (the bag plus the off-hand at
/// index 36) since 0.2.41 and 36 before it: the whole list is walked, whatever
/// its length.
fn stacks_name_an_author(stacks: &[Option<ItemStack>]) -> bool {
    stacks.iter().any(stack_names_an_author)
}

fn chest_names_an_author(chest: &ChestData) -> bool {
    stacks_name_an_author(&chest.slots)
}

fn saved_slot_names_an_author(slot: &SavedSlot) -> bool {
    match slot {
        SavedSlot::Plan { data } => plan_names_an_author(data),
        SavedSlot::Empty
        | SavedSlot::Block { .. }
        | SavedSlot::Tool { .. }
        | SavedSlot::Material { .. }
        | SavedSlot::Armour { .. }
        | SavedSlot::Book { .. } => false,
    }
}

fn item_slot_names_an_author(slot: &SavedItemSlot) -> bool {
    match slot {
        SavedItemSlot::Saved(saved) => saved_slot_names_an_author(saved),
        // A marker is a hash, never a body: it names nobody.
        SavedItemSlot::Plan { .. } => false,
    }
}

/// A saved pet: only the steeds carry a cargo pack (Steed2's chest, Steed3's
/// marker-safe slots).
fn pet_names_an_author(pet: &SavedTamedPet) -> bool {
    match &pet.data {
        SavedTamedPetData::Steed2 { pack, .. } => pack.as_ref().is_some_and(chest_names_an_author),
        SavedTamedPetData::Steed3 { pack, .. } => {
            pack.as_ref().is_some_and(|slots| slots.iter().any(item_slot_names_an_author))
        }
        SavedTamedPetData::Wolf(_)
        | SavedTamedPetData::Nostrich(_)
        | SavedTamedPetData::Companion { .. }
        | SavedTamedPetData::Companion2 { .. }
        | SavedTamedPetData::Authored { .. }
        | SavedTamedPetData::Blimp { .. }
        | SavedTamedPetData::Steed { .. } => false,
    }
}

fn player_names_an_author(player: &PlayerSaveData) -> bool {
    let PlayerSaveData {
        inventory,
        tamed_pets,
        // Nothing below can hold a Plan: a position, health and hunger numbers,
        // a spawn point, village reputation, armour (`SavedArmourPiece` is a
        // slot, a material and a durability), kill and bounty counters.
        x: _, y: _, z: _, yaw: _, pitch: _, health: _, hotbar_slot: _, spawn_pos: _, hunger: _,
        reputation: _, armour_slots: _, kill_counter: _, bounties_claimed: _,
        // The crafting grid and the cursor are runtime-only (`craft_ui`,
        // `PlayerSlot`): a save never holds them, so there is nothing to walk.
    } = player;
    inventory.iter().any(saved_slot_names_an_author) || tamed_pets.iter().any(pet_names_an_author)
}

/// True when any Plan in `save` names an author, in its own field or in any link
/// of its derivation chain.
pub(super) fn save_holds_a_plan_author(save: &WorldSave) -> bool {
    let WorldSave {
        // Item stacks and Plans, one holder at a time.
        inventory, players, player_offhands, furnaces, vendors, chests, auctions, latent_prints,
        construction_anchors, architect_plaques, face_blueprints, carts, graves, power_devices,
        item_frames, composters, dispensers, saved_mobs,
        // Nothing below can hold a Plan. `campfires` and `drying_racks` hold
        // materials and log species only; `hives`, `tip_jars`, `plots`,
        // `market_hubs`, the village, raid, bounty and hideout tables, the wall
        // overlays and blank paper, `workshop` (blocks and mobs as targets),
        // waypoints, block meta, signs, locked slot indices, the hostile-act
        // ledger, rigs and their clips, exhibits and the Satoshi state hold
        // numbers, names and positions.
        seed: _, player_x: _, player_y: _, player_z: _, player_health: _, hotbar_slot: _,
        campfires: _, drying_racks: _, hives: _, tip_jars: _, plots: _, market_hubs: _,
        village_anchors: _, populated_villages: _, village_bells: _, village_treasuries: _,
        active_raids: _, raid_scheduler: _, raid_kills: _, brigand_hideouts: _, bounties: _,
        bounty_next_id: _, bounty_last_refresh_tick: _, face_overlays: _, face_blueprint_blanks: _,
        workshop: _, waypoints: _, block_meta: _, signs: _, locked_slots: _, hostile_acts: _,
        rigs: _, exhibits: _, satoshi: _, rig_clips: _,
        // A bound personal snapshot is opaque bytes, and `pack_world` refuses to
        // archive one at all, so no export ever carries it.
        local_personal: _,
        // Giver NPCs: positions, health and a villager component; the validator
        // refuses a commission, and no item is held.
        quest_world: _,
        // Clock, generator and weather: numbers.
        worldgen_version: _, authority_clock: _, weather_clear_until: _,
        // Hashes, counts and cells: `plan_builds` is keyed by a Plan's content
        // hash, never by a body; the rest hold regions, seats and job numbers.
        // `block_authors` and `plot_succession` are dropped by the scrub.
        block_authors: _, region_use: _, plan_builds: _, plot_succession: _, site_boards: _,
        // Field 64 holds the Place table (cells, counts, keys): no Plan, no item.
        places: _,
        // Field 65 (the keep) holds deflated Plan bodies, read first (decision 2): each blob under the
        // store's 16 MiB bound and without the marker check (`plan_keep_save::export_reading`).
        plan_keep,
        // Fields 66 and 67 (Tier 3 S11) hold design hashes, keys and marks: no Plan, no item.
        plan_makers: _, plan_marks: _, gates: _, works: _,
        // Sign writers are washed by `book_writers`; they hold no Plan.
        sign_writers: _,
        // Field 71 names bodies field 65 holds (read above) and is washed by the scrub; it holds no Plan.
        library_shelves: _,
        crop_clocks: _,
    } = save;

    crate::plan_keep_save::keep_names_an_author(plan_keep, plan_names_an_author)
        || inventory.iter().any(saved_slot_names_an_author)
        || players.iter().any(player_names_an_author)
        || player_offhands.as_ref().is_some_and(|slots| slots.iter().any(saved_slot_names_an_author))
        || furnaces.iter().any(|f| {
            stack_names_an_author(&f.data.input)
                || stack_names_an_author(&f.data.fuel)
                || stack_names_an_author(&f.data.output)
        })
        || vendors.iter().any(|v| {
            stack_names_an_author(&v.data.slot) || stack_names_an_author(&v.data.barter_request)
        })
        || chests.iter().any(|c| chest_names_an_author(&c.data))
        || auctions.iter().any(|a| stack_names_an_author(&a.data.lot))
        || latent_prints.iter().any(|p| plan_names_an_author(&p.data.plan_data))
        || construction_anchors.iter().any(|a| {
            plan_names_an_author(&a.data.plan)
                || a.data.locked_materials.iter().any(|s| item_names_an_author(&s.item))
        })
        || architect_plaques.iter().any(|p| p.chain.chain.iter().any(link_names_an_author))
        || face_blueprints.iter().any(|b| plan_names_an_author(&b.plan))
        || carts.iter().any(|c| chest_names_an_author(&c.data.cargo))
        || graves.iter().any(|g| stacks_name_an_author(&g.data.slots))
        || power_devices.iter().any(|d| {
            d.data.fuel.as_ref().is_some_and(|f| {
                stack_names_an_author(&f.input)
                    || stack_names_an_author(&f.fuel)
                    || stack_names_an_author(&f.output)
            })
        })
        || item_frames.iter().any(|f| stack_names_an_author(&f.data.item))
        || composters.iter().any(|c| {
            stack_names_an_author(&c.data.input)
                || stack_names_an_author(&c.data.fuel)
                || stack_names_an_author(&c.data.output)
        })
        || dispensers.iter().any(|d| chest_names_an_author(&d.data.chest))
        || saved_mobs.iter().any(pet_names_an_author)
}
