//! Tier 3 S1 step 4b — what the Places reads see of a real world: a Shelf or a Commons Stone in an
//! evicted column (T §4.5, §4.7: anywhere in the Place), and every heat source (§5.1: no cap).

use super::places::host;
use crate::block;
use crate::bloom::natural::NaturalCache;
use crate::item::{ItemStack, MaterialId};
use crate::places::scan::ScanSource;
use crate::places::state::{PlaceKey, MARK_KITCHEN};
use crate::places::step::StepReads;
use crate::places_reads::WorldReads;
use crate::shelf::LOOTED_BIT;
use crate::test_harness::TestHost;

const KEY: PlaceKey = PlaceKey::new(2, 2);

fn reads_of<'a>(h: &'a TestHost, memo: &'a mut NaturalCache, ecs: &'a hecs::World) -> WorldReads<'a> {
    WorldReads::new(&h.server.world, memo, &h.server.biome_gen, &h.server.registry, ecs, &[], 0)
}

#[test]
fn a_looted_shelf_in_an_evicted_column_still_counts_for_the_day_mark_and_the_ask() {
    let mut h = host(2);
    // A Shelf at the far side of the footprint, in column (6, 6): looted, and holding more than a quarter.
    h.server.world.set_block(100, 64, 100, block::COMMONS_SHELF);
    h.server.world.set_meta((100, 64, 100), LOOTED_BIT | 90);
    assert!(h.server.world.evict_column(6, 6), "the column was edited, so it is kept in the evicted store");
    assert!(!h.server.world.column_holds_blocks(6, 6), "and it is no longer live");
    let ecs = hecs::World::new();
    let mut memo = NaturalCache::default();
    let reads = reads_of(&h, &mut memo, &ecs);
    assert!(reads.day_reads(KEY).shelf_looted, "the day mark sees the looted Shelf the evicted column holds");
    assert!(reads.count_reads(KEY).shelf_filled, "and 'fill the shelf' sees a stocked one");
    // Nothing of the kind in a footprint the Shelf is not in.
    let far = PlaceKey::new(40, 40);
    assert!(!reads.day_reads(far).shelf_looted);
    assert!(!reads.count_reads(far).shelf_filled);
}

#[test]
fn a_commons_stone_in_an_evicted_column_still_counts_for_the_recount() {
    let mut h = host(2);
    h.server.world.set_block(100, 64, 100, block::COMMONS_STONE);
    assert!(h.server.world.evict_column(6, 6));
    let ecs = hecs::World::new();
    let mut memo = NaturalCache::default();
    let reads = reads_of(&h, &mut memo, &ecs);
    assert!(reads.count_reads(KEY).commons_stone, "a Commons Stone anywhere in the Place counts, loaded or not");
    assert!(!reads.count_reads(PlaceKey::new(40, 40)).commons_stone);
}

#[test]
fn every_heat_source_counts_not_the_first_sixty_four() {
    let mut h = host(2);
    // 72 furnaces low in the column (a 6 x 6 block, two layers high), then an Oven higher up with a
    // food chest beside it, ten blocks from the nearest furnace: only the Oven makes the kitchen.
    for y in 64..66 {
        for x in 32..38 {
            for z in 32..38 {
                h.server.world.set_block(x, y, z, block::FURNACE);
            }
        }
    }
    h.server.world.set_block(47, 70, 47, block::OVEN);
    h.insert_chest_with(47, 70, 46, &[ItemStack::new_material(MaterialId::Bread, 3)]);
    let ecs = hecs::World::new();
    let mut memo = NaturalCache::default();
    let col = reads_of(&h, &mut memo, &ecs).read_column(2, 2).expect("a loaded column reads");
    assert_ne!(col.marks & MARK_KITCHEN, 0, "the 73rd heat source counts as the first");
}
