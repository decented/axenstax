//! Tier 3 S9 — Great Works (Spec W §3, `docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`).
//!
//! S9-1 builds the four blocks and the rules that hold for them before any Work exists:
//! - which of them are keyed by their cell ([`is_work_keyed`], read by `places::protect::is_cell_keyed`, so
//!   they are blast-proof, never pushed and never lit);
//! - which are never items ([`never_an_item`]: the Work Plaque and the Ribbon, which only the authority
//!   writes; every item path asks this or lists the same ids);
//! - what a joined seat may not do in S9 ([`joined_placement_refusal`], [`joined_use_refusal`]), with the
//!   server's own guard in `HostedServer::validate_block_edit_as`;
//! - the Work definitions and their stage Plans ([`def`]), linted by `test_integration::works_lint`.
//!
//! Nothing here holds state yet: field 69 is S9-2. This module never reads a persona (no `Stamp::now`,
//! no `current_owner_pubkey`; `works_lint` pins that for every file under `works/`).
//!
//! Not to be confused with `places::works`, the Works MACHINES (Sawmill, Stone Mill, Bloomery, Gas Works).

pub mod def;
#[cfg(test)]
mod lighthouse_gen;

use crate::block::{self, BlockId};

/// The toast a joined seat sees when it tries to place a Foundation Stone or a Keystone (owner call 10: no
/// joined seat sets either in S9). The block is the "Cornerstone" to the player.
pub const TOAST_SET_ON_HOST: &str = "Cornerstones and Keystones are set on the host's own screen for now.";

/// The toast a joined seat sees when it uses a Foundation Stone, a Work Plaque or a Ribbon until S9-9 brings
/// the joined Work window.
pub const TOAST_RAISED_ON_HOST: &str = "Great Works are raised on the host's own screen for now.";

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

/// What a joined seat's Use on `target` is answered with until S9-9: the Foundation Stone, a Work Plaque or
/// a Ribbon open nothing for a joiner yet. `None` for a local seat and every other block.
pub fn joined_use_refusal(target: BlockId, joined: bool) -> Option<&'static str> {
    match target {
        block::WORK_STONE | block::WORK_PLAQUE | block::RIBBON if joined => Some(TOAST_RAISED_ON_HOST),
        _ => None,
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
        for id in [block::WORK_STONE, block::WORK_PLAQUE, block::RIBBON] {
            assert_eq!(joined_use_refusal(id, true), Some(TOAST_RAISED_ON_HOST));
            assert_eq!(joined_use_refusal(id, false), None);
        }
        assert_eq!(joined_use_refusal(block::WORK_KEYSTONE, true), None, "a Keystone has no use");
    }
}
