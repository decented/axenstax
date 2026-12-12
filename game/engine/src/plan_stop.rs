//! Stopping an Auto build. Only an unused paid lock moves, directly to the
//! chosen open chest. Both sides of that move live in the same world save.
//! No bag prediction, drops, deferred credit or change to a placed cell.

use crate::authorship::AuthorKey;
use crate::chest::ChestTier;
use crate::item_actions::ItemNote;
use crate::world::World;
use web_time::{Duration, Instant};

type Cell = (i32, i32, i32);

/// An ordinary job, identified even if the same owner reuses the anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Job {
    pub anchor: Cell,
    pub generation: u64,
}

/// Joined seats may start two builds. An open chest offers up to two
/// stops, without sending the Plan, any name, or the starter's key.
pub(crate) type Offers = [Option<Offer>; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) struct Offer {
    pub anchor: [i32; 3],
    pub ticket: [u8; 16],
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pending {
    pub attach_gen: u32,
    pub respawns: u32,
    pub job: Job,
    pub chest: [i32; 3],
    pub offer: Offer,
}

fn job_for(world: &World, anchor: Cell, key: &AuthorKey) -> Option<Job> {
    let generation = world.authors.job_for(anchor, key)?;
    let data = world.construction_anchors.get(&anchor)?;
    if data.anchor != anchor
        || data.builder_credit.is_some()
        || crate::works::build::is_work_anchor(world, anchor)
        || crate::plan::build_is_complete(world, anchor)
    {
        return None;
    }
    Some(Job { anchor, generation })
}

fn ordinary(world: &World, at: Cell) -> bool {
    let Some(tier) = ChestTier::from_block(world.get_block(at.0, at.1, at.2)) else {
        return false;
    };
    tier != ChestTier::Shelf
        && world
            .chest_at(at)
            .is_some_and(|c| c.tier == tier && c.slots.len() == tier.slots())
}

pub(crate) fn choices(world: &World, chest: Cell, key: &AuthorKey) -> Vec<Job> {
    if !ordinary(world, chest) {
        return Vec::new();
    }
    let mut jobs: Vec<_> = world
        .construction_anchors
        .keys()
        .filter_map(|&a| job_for(world, a, key))
        .collect();
    jobs.sort_unstable_by_key(|j| j.anchor);
    jobs
}

/// The caller checks the actor, their open container, reach and edit rights
/// in this call. Even an already spent or replaced job must fail closed.
pub(crate) fn stop(world: &mut World, chest: Cell, key: &AuthorKey, job: Job) -> Result<(), ItemNote> {
    if !ordinary(world, chest) || job_for(world, job.anchor, key) != Some(job) {
        return Err(ItemNote::LookAgain);
    }
    let data = &world.construction_anchors[&job.anchor];
    let mut after = world.chest_at(chest).ok_or(ItemNote::LookAgain)?.clone();
    // Only the lock knows what was paid and remains. Repricing against
    // today's Place would refund free cells or reissue a restored debit.
    if !data.is_creative_build {
        let mut remaining = data.locked_materials.clone();
        remaining.sort_by_key(crate::plan::spill_order_key);
        for stack in remaining {
            if !matches!(stack.item, crate::item::Item::Block(_)) {
                return Err(ItemNote::LookAgain);
            }
            if after.try_insert(stack).count != 0 {
                return Err(ItemNote::InventoryFull);
            }
        }
    }
    crate::plan::retire_cancelled(world, job.anchor).ok_or(ItemNote::LookAgain)?;
    world.insert_chest(chest, after);
    Ok(())
}

impl crate::GameState {
    fn local_stop_key(&self, pidx: usize, chest: Cell) -> Option<AuthorKey> {
        let p = self.players.get(pidx)?;
        if p.is_dead()
            || p.open_chest != Some(chest)
            || !self.play_mode.can_edit_world()
            || !crate::container_window::container_in_reach(p.player.eye_pos(), chest.into())
            || (!self.is_creative && crate::plot::is_in_foreign_plot(&self.world.plots, chest.0, chest.2, pidx))
        {
            return None;
        }
        self.author_for_seat(pidx)
    }

    pub(crate) fn local_stop_choices(&self, pidx: usize, chest: Cell) -> Vec<Job> {
        self.local_stop_key(pidx, chest)
            .map_or_else(Vec::new, |key| choices(&self.world, chest, &key))
    }

    pub(crate) fn stop_local_job(&mut self, pidx: usize, chest: Cell, job: Job) {
        let result = self
            .local_stop_key(pidx, chest)
            .ok_or(ItemNote::NotNow)
            .and_then(|key| stop(&mut self.world, chest, &key, job));
        self.show_stop_result(result);
    }

    pub(crate) fn show_stop_result(&mut self, result: Result<(), ItemNote>) {
        let line = match result {
            Ok(()) => "Auto stopped. Placed blocks stay. Any unused blocks are in the chest.",
            Err(ItemNote::InventoryFull) => "The build continues. Make room and reopen the chest, or try a larger one.",
            Err(_) => "Couldn’t stop that build. Open a chest again to see what’s still building.",
        };
        self.toast = Some((line.into(), Instant::now() + Duration::from_secs(4)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{block, chest::ChestData, item::ItemStack, plan};

    const OWNER: AuthorKey = AuthorKey::Local(1);
    const AT: Cell = (2, 63, 1);
    const CHEST: Cell = (1, 64, 1);

    fn start(w: &mut World, locked: u8) -> Job {
        let stones = vec![ItemStack::new_block(block::STONE, locked)];
        plan::insert_build(w, plan::PlanData::debug_3x3_stone(), 0, AT, stones, false);
        w.authors.set_starter(AT, Some(&OWNER));
        choices(w, CHEST, &OWNER)[0]
    }

    fn rig() -> World {
        let mut w = World::new();
        for x in AT.0..AT.0 + 3 {
            for z in AT.2..AT.2 + 3 {
                w.set_block(x, AT.1, z, block::DIRT);
                w.set_block(x, AT.1 + 1, z, block::STONE);
                w.set_block(x, AT.1 + 1, z, block::AIR);
            }
        }
        w.set_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
        w.insert_chest(CHEST, ChestData::new());
        w
    }

    #[test]
    fn not_even_a_partial_return_if_one_block_would_not_fit() {
        let mut w = rig();
        let job = start(&mut w, 130);
        w.places.crews.insert(AT);
        let mut chest = ChestData::new();
        chest.slots.fill(Some(ItemStack::new_block(block::DIRT, 64)));
        chest.slots[..2].fill(None);
        chest.slots[2] = Some(ItemStack::new_block(block::STONE, 63));
        w.insert_chest(CHEST, chest.clone());
        assert_eq!(stop(&mut w, CHEST, &OWNER, job), Err(ItemNote::InventoryFull));
        assert_eq!(w.chest_at(CHEST), Some(&chest));
        assert_eq!(w.construction_anchors[&AT].locked_materials[0].count, 130);
        assert!(w.places.crews.contains(&AT));
        w.chest_at_mut(CHEST).unwrap().slots[3] = None;
        stop(&mut w, CHEST, &OWNER, job).unwrap();
        let counts: Vec<_> = w.chest_at(CHEST).unwrap().slots[..4]
            .iter()
            .flatten()
            .map(|s| s.count)
            .collect();
        assert_eq!(counts, [64, 64, 64, 1]);
        assert!(!w.places.crews.contains(&AT));
        assert!(!w.construction_anchors.contains_key(&AT));
        assert_eq!(w.authors.starter(AT), None);
        assert_eq!(stop(&mut w, CHEST, &OWNER, job), Err(ItemNote::LookAgain));
    }

    #[test]
    fn no_shelf_commission_foreign_or_creative_return_and_no_stop_of_a_replacement() {
        let mut w = rig();
        let first = start(&mut w, 9);
        let other = AuthorKey::Local(0);
        assert!(choices(&w, CHEST, &other).is_empty());
        assert_eq!(stop(&mut w, CHEST, &other, first), Err(ItemNote::LookAgain));
        w.set_block(CHEST.0, CHEST.1, CHEST.2, block::COMMONS_SHELF);
        w.insert_chest(CHEST, ChestData::for_tier(ChestTier::Shelf));
        assert!(choices(&w, CHEST, &OWNER).is_empty());
        assert_eq!(stop(&mut w, CHEST, &OWNER, first), Err(ItemNote::LookAgain));
        w.set_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
        w.insert_chest(CHEST, ChestData::new());
        w.construction_anchors.get_mut(&AT).unwrap().builder_credit = Some(crate::builder::BuilderCredit {
            villager_name: "Fern".into(),
            village_name: None,
            commissioner_npub: String::new(),
        });
        assert_eq!(stop(&mut w, CHEST, &OWNER, first), Err(ItemNote::LookAgain));
        let replacement = start(&mut w, 9);
        assert_ne!(replacement, first);
        assert_eq!(stop(&mut w, CHEST, &OWNER, first), Err(ItemNote::LookAgain));
        w.construction_anchors.get_mut(&AT).unwrap().is_creative_build = true;
        stop(&mut w, CHEST, &OWNER, replacement).unwrap();
        assert_eq!(w.chest_at(CHEST).unwrap().occupied(), 0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_last_beat_and_a_stop_cannot_both_win_across_a_restart() {
        let _guard = crate::save::WorldsRootGuard::new("auto-stop-final");
        for stop_first in [false, true] {
            let name = format!("auto-stop-{stop_first}");
            let mut server = crate::server::GameServer::new(2, name.clone(), 42);
            server.world = rig();
            let w = &mut server.world;
            start(w, 9);
            for _ in 0..4 {
                plan::tick_build_reporting(w, AT);
            }
            assert_eq!(w.construction_anchors[&AT].placed_index, 8);
            server.try_save().unwrap();
            drop(server);
            let reopen = || {
                let mut s = crate::server::GameServer::new(2, name.clone(), 42);
                s.initial_load_generating(false).unwrap();
                s
            };
            let mut back = reopen();
            let w = &mut back.world;
            let job = choices(w, CHEST, &OWNER)[0];
            if stop_first {
                stop(w, CHEST, &OWNER, job).unwrap();
                assert!(plan::tick_build_reporting(w, AT).placed.is_empty());
                assert!(plan::complete_build(w, AT).is_none());
            } else {
                assert_eq!(plan::tick_build_reporting(w, AT).placed.len(), 1);
                assert_eq!(stop(w, CHEST, &OWNER, job), Err(ItemNote::LookAgain));
                assert!(plan::complete_build(w, AT).unwrap().leftovers.is_empty());
            }
            back.try_save().unwrap();
            drop(back);
            let back = reopen();
            assert!(!back.world.construction_anchors.contains_key(&AT));
            assert!(back.world.authors.starter(AT).is_none());
            let expected = stop_first.then(|| ItemStack::new_block(block::STONE, 1));
            assert_eq!(back.world.chest_at(CHEST).unwrap().slots[0], expected);
            if stop_first {
                let standing = plan::PlanData::debug_3x3_stone()
                    .cells
                    .iter()
                    .filter(|cell| {
                        let (x, y, z) = plan::stamp_destination(AT, cell);
                        back.world.get_block(x, y, z) == block::STONE && back.world.author_at(x, y, z) == Some(&OWNER)
                    })
                    .count();
                assert_eq!(standing, 8);
            }
        }
    }
}
