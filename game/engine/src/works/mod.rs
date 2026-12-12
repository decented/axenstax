//! Tier 3 S9 — Great Works (Spec W §3, `docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`).
//!
//! S9-1 builds the four blocks and the rules that hold for them before any Work exists:
//! - which of them are keyed by their cell ([`is_work_keyed`], read by `places::protect::is_cell_keyed`, so
//!   they are blast-proof, never pushed and never lit);
//! - which are never items ([`never_an_item`]: the Work Plaque and the Ribbon, which only the authority
//!   writes; every item path asks this or lists the same ids);
//! - what a joined seat may not do in S9 ([`joined_placement_refusal`]; S9-9's joined window is [`joined_window_target`]), with the
//!   server's own guard in `HostedServer::validate_block_edit_as`;
//! - the Work definitions and their stage Plans ([`def`]), linted by `test_integration::works_lint`.
//!
//! S9-2 adds field 69 ([`state`], [`table`], [`save`]). S9-3 adds the keys and the one participant rule
//! ([`keys`]), the site rule ([`site`]), the pick and the stone's abandonment ([`pick`]), the window holder
//! ([`holder`]) and the works phase ([`phase`], `SimSystem::Works`). This module never reads a persona by two
//! reads (no `Stamp::now`, no `current_owner_pubkey`; `works_lint` pins that for every file under `works/`): a
//! persona comes from `persona_bound::Stamp::at` or a seat-0 commit's binding.
//!
//! Not to be confused with `places::works`, the Works MACHINES (Sawmill, Stone Mill, Bloomery, Gas Works).

pub mod build;
pub mod def;
pub mod garden;
pub mod holder;
pub mod irrigation;
pub mod keys;
pub mod names;
pub mod phase;
pub mod pick;
pub mod plaque;
pub mod raise;
pub mod save;
pub mod scrub;
pub mod site;
pub mod sockets;
pub mod state;
pub mod table;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod aqueduct;
#[cfg(test)]
mod lighthouse_gen;
#[cfg(test)]
mod station_gen;

use crate::block::{self, BlockId};

/// The toast a joined seat sees when it tries to place a Foundation Stone or a Keystone (owner call 10: no
/// joined seat sets either in S9). The block is the "Cornerstone" to the player.
pub const TOAST_SET_ON_HOST: &str = "Cornerstones and Keystones are set on the host's own screen for now.";


/// Is this one of the Great Works blocks keyed by its cell (T §7.5): the Foundation Stone, a Keystone and the
/// Work Plaque? Their state is the Work's record at that cell, so they hold against every blast, are never
/// moved by a piston and are never lit. The Ribbon is not keyed: it is a hanging, and breaks like one.
/// `places::protect::is_cell_keyed` reads this and nothing else adds them.
pub const fn is_work_keyed(id: BlockId) -> bool {
    matches!(id, block::WORK_STONE | block::WORK_KEYSTONE | block::WORK_PLAQUE)
}

/// Is this block never an item (Spec W §0 call 4, the plan's "never an item" pins)? The Work Plaque and the
/// Ribbon are written only by the authority (the raising and a thanks): no drop, `/give`, Creative palette,
/// pick-block, Plan capture, Plan stamp or `/we` copy can make or carry one, and a joined edit that places one
/// is refused. Every one of those paths asks this (or, for a `const` list, holds the same two ids, pinned by
/// `never_an_item_ids_are_on_every_const_list`).
pub const fn never_an_item(id: BlockId) -> bool {
    matches!(id, block::WORK_PLAQUE | block::RIBBON)
}

/// The two never-an-item ids, for the `const` lists that cannot call [`never_an_item`].
pub const NEVER_AN_ITEM: [BlockId; 2] = [block::WORK_PLAQUE, block::RIBBON];

/// What a joined seat's placement of `placeable` is refused with, before anything is taken or predicted
/// (owner call 10): a Foundation Stone or a Keystone is set on the host's own screen in S9. `None` for a
/// local seat (standalone, a host's own seats) and for every other block. The server refuses the same edit
/// whatever a modified client sends (`EditRefusal::WorkLater`), with no refund and no item.
pub fn joined_placement_refusal(placeable: Option<BlockId>, joined: bool) -> Option<&'static str> {
    match placeable {
        Some(block::WORK_STONE | block::WORK_KEYSTONE) if joined => Some(TOAST_SET_ON_HOST),
        _ => None,
    }
}

/// Tier 3 S9-9 — what a joined seat's Use on `target` at `cell` opens: the joined Great Works window (packet 85) on
/// the Foundation Stone (read-only), a Work Plaque or a Ribbon. `None` for a local seat and every other block.
pub fn joined_window_target(target: BlockId, joined: bool, cell: [i32; 3]) -> Option<crate::works_wire::WorkTarget> {
    use crate::works_wire::WorkTarget;
    match target {
        block::WORK_STONE if joined => Some(WorkTarget::Stone(cell)),
        block::WORK_PLAQUE if joined => Some(WorkTarget::Plaque(cell)),
        block::RIBBON if joined => Some(WorkTarget::Ribbon(cell)),
        _ => None,
    }
}

/// Saves holding a Work Plaque or a Ribbon among stones, for the scrub's tests (the S9-1 fix round).
#[cfg(test)]
pub(crate) mod fixtures {
    use crate::block::{RIBBON, STONE, WORK_PLAQUE};
    use crate::item::{Item, ItemStack};
    use crate::save::{SavedChest, SavedDispenser, SavedGrave, SavedItemFrame, WorldSave};

    /// A chest, a dispenser, an item frame and a grave, each holding a never-item stack beside a stone.
    pub(crate) fn plant_containers(save: &mut WorldSave) {
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = Some(ItemStack::new_block(RIBBON, 3));
        chest.slots[1] = Some(ItemStack::new_block(STONE, 5));
        chest.slots[2] = Some(ItemStack::new_block(WORK_PLAQUE, 1));
        save.chests.push(SavedChest { x: 1, y: 64, z: 1, data: chest });
        let mut d = crate::dispenser::DispenserData::new();
        d.chest.slots[0] = Some(ItemStack::new_block(RIBBON, 1));
        d.chest.slots[1] = Some(ItemStack::new_block(STONE, 1));
        save.dispensers.push(SavedDispenser { x: 2, y: 64, z: 1, data: d });
        let frame = crate::item_frame::ItemFrameData { item: Some(ItemStack::new_block(WORK_PLAQUE, 1)), rotation: 0 };
        save.item_frames.push(SavedItemFrame { x: 3, y: 64, z: 1, data: frame });
        let grave = crate::grave::GraveData::from_snapshot(
            vec![Some(ItemStack::new_block(RIBBON, 2)), Some(ItemStack::new_block(STONE, 1))],
            0,
        );
        save.graves.push(SavedGrave { x: 4, y: 64, z: 1, data: grave });
    }

    fn units(slots: &[Option<ItemStack>], never: bool) -> u32 {
        slots
            .iter()
            .flatten()
            .filter(|s| matches!(s.item, Item::Block(b) if super::never_an_item(b) == never && (never || b == STONE)))
            .map(|s| u32::from(s.count))
            .sum()
    }

    /// (never-item units, stone units) in the planted containers of `save`.
    pub(crate) fn planted_left(save: &WorldSave) -> (u32, u32) {
        let mut n = (0, 0);
        let mut add = |slots: &[Option<ItemStack>]| {
            n.0 += units(slots, true);
            n.1 += units(slots, false);
        };
        save.chests.iter().for_each(|c| add(&c.data.slots));
        save.dispensers.iter().for_each(|d| add(&d.data.chest.slots));
        save.item_frames.iter().for_each(|f| add(std::slice::from_ref(&f.data.item)));
        save.graves.iter().for_each(|g| add(&g.data.slots));
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyed_and_never_an_item_sets_are_exactly_the_plans() {
        for id in 0..crate::block::BlockRegistry::new().len() as BlockId {
            assert_eq!(is_work_keyed(id), matches!(id, block::WORK_STONE | block::WORK_KEYSTONE | block::WORK_PLAQUE), "keyed {id}");
            assert_eq!(never_an_item(id), NEVER_AN_ITEM.contains(&id), "never an item {id}");
        }
        assert!(!is_work_keyed(block::RIBBON), "a Ribbon is a hanging, not keyed");
    }

    #[test]
    fn a_joined_seat_is_refused_a_stone_or_keystone_and_a_local_seat_is_not() {
        for id in [block::WORK_STONE, block::WORK_KEYSTONE] {
            assert_eq!(joined_placement_refusal(Some(id), true), Some(TOAST_SET_ON_HOST));
            assert_eq!(joined_placement_refusal(Some(id), false), None, "a local seat places it");
        }
        for id in [block::COBBLESTONE, block::HEARTH, block::WORK_PLAQUE, block::RIBBON] {
            assert_eq!(joined_placement_refusal(Some(id), true), None, "{id}: not this rule");
        }
        assert_eq!(joined_placement_refusal(None, true), None);
        use crate::works_wire::WorkTarget;
        let c = [1, 2, 3];
        assert_eq!(joined_window_target(block::WORK_STONE, true, c), Some(WorkTarget::Stone(c)), "S9-9: the joined stone window");
        assert_eq!(joined_window_target(block::WORK_PLAQUE, true, c), Some(WorkTarget::Plaque(c)));
        assert_eq!(joined_window_target(block::RIBBON, true, c), Some(WorkTarget::Ribbon(c)));
        for id in [block::WORK_STONE, block::WORK_PLAQUE, block::RIBBON] {
            assert_eq!(joined_window_target(id, false, c), None, "a local seat opens its own windows");
        }
        assert_eq!(joined_window_target(block::WORK_KEYSTONE, true, c), None, "a Keystone has no use");
    }
}
