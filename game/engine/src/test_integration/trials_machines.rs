//! The machine trials' arenas (Trials audit P1-8), built into a world the way a fresh trial lays them
//! (`arena_build::build_arena` on a flat floor), and checked against the real rules they teach: the
//! Mill Yard's hopper leads to its chest and its grove is in reach, the Stone Mill's patch is natural
//! stone, the Bloomery's mill patch is in feed reach, and in Catch the Wind no wind turbine under the
//! leaves ever turns while one above the treetops always does on a clear day.
use crate::block;
use crate::places::{grove, mill, works};
use crate::scenario::{named_builtin_def, ArenaSetup};
use crate::world::World;

/// The flat world's floor (`World::generate_flat_column`): grass at 79, bedrock under it. The player
/// stands at y 80, which is the arena's origin.
const FLOOR: i32 = 79;
const ORIGIN: (i32, i32, i32) = (0, FLOOR + 1, 0);

fn arena_world(token: &str) -> World {
    let def = named_builtin_def(token).unwrap();
    assert_eq!(def.world_type.as_deref(), Some("flat"), "{token} is on flat ground");
    let arena: ArenaSetup = def.arena.expect("an arena");
    let mut world = World::new();
    for x in -16..=16 {
        for z in -16..=16 {
            world.set_block(x, FLOOR - 1, z, block::BEDROCK);
            world.set_block(x, FLOOR, z, block::GRASS);
        }
    }
    let (mut water, mut lava, mut ecs) =
        (crate::water::WaterSystem::new(), crate::lava::LavaSystem::new(), hecs::World::new());
    crate::arena_build::build_arena(&mut world, &mut water, &mut lava, &mut ecs, &crate::block::BlockRegistry::new(), ORIGIN, &arena);
    world
}

fn at(d: (i32, i32, i32)) -> (i32, i32, i32) {
    (ORIGIN.0 + d.0, ORIGIN.1 + d.1, ORIGIN.2 + d.2)
}

#[test]
fn the_mill_yards_hopper_leads_to_its_chest_and_a_grove_stands_in_reach() {
    let mut world = arena_world("mill-yard");
    let hopper = at((3, 0, 0));
    assert_eq!(world.get_block(hopper.0, hopper.1, hopper.2), block::HOPPER);
    // The Sawmill goes on the hopper, as the player sets it.
    let saw = (hopper.0, hopper.1 + 1, hopper.2);
    world.set_block(saw.0, saw.1, saw.2, block::SAWMILL);
    works::follow_block(&mut world, saw, block::AIR, block::SAWMILL);
    assert_eq!(mill::destination(&world, works::SAWMILL_KIND, saw), Some(at((3, -1, 0))), "the chest under the hopper");
    let sight = grove::look(&world, saw);
    assert_ne!(sight.grove, 0, "four oaks make a grove");
    let tree = sight.trees.first().expect("a grown tree in reach");
    assert_eq!(tree.cells.len(), 4, "a four-log oak: sixteen planks");
    // The lever's post stands beside the mill's cell.
    let post = at((3, 0, 1));
    assert_eq!(world.get_block(post.0, post.1, post.2), block::COBBLESTONE);
}

#[test]
fn the_stone_mills_patch_is_natural_stone_it_may_stand_on() {
    let world = arena_world("stone-mill");
    for x in 2..=6 {
        for z in -2..=2 {
            let cell = at((x, 0, z));
            assert_eq!(works::placement_refusal(&world, block::STONE_MILL, cell), None, "{cell:?}");
        }
    }
    // Off the patch it is refused: the patch is the place to put it.
    assert!(works::placement_refusal(&world, block::STONE_MILL, at((0, 0, 0))).is_some());
}

#[test]
fn the_bloomerys_hopper_leads_to_its_chest_and_its_mill_patch_is_in_feed_reach() {
    let world = arena_world("bloomery");
    let bloom = at((4, 1, 2));
    assert_eq!(world.get_block(bloom.0, bloom.1 - 1, bloom.2), block::HOPPER);
    assert_eq!(mill::destination(&world, works::BLOOMERY_KIND, bloom), Some(at((4, -1, 2))));
    for x in 2..=4 {
        for z in -5..=-3 {
            let spot = at((x, 0, z));
            assert_eq!(works::placement_refusal(&world, block::STONE_MILL, spot), None);
            let d = [spot.0.abs_diff(bloom.0), spot.1.abs_diff(bloom.1), spot.2.abs_diff(bloom.2)];
            assert!(d.iter().all(|&a| a <= mill::FEED_REACH), "{spot:?} feeds the Bloomery");
            assert!(d.iter().map(|a| a * a).sum::<u32>() <= mill::FEED_REACH * mill::FEED_REACH);
        }
    }
}

/// The wind on a clear day at `tick` (the trial locks the weather clear), sea-level sample.
fn clear_wind(tick: u64) -> crate::wind::WindSample {
    crate::wind::sample(tick, crate::weather::Weather::default(), 0x5EED_1234, crate::biome::SEA_LEVEL)
}

#[test]
fn under_the_leaves_a_wind_turbine_never_turns_and_above_them_it_always_does() {
    let mut world = arena_world("wind-turbine");
    let registry = block::BlockRegistry::new();
    // The arena's lamp got its power device, so cable can light it.
    let lamp = at((6, 0, 0));
    assert!(world.power_device_at(lamp).is_some(), "an arena lamp is a working lamp");
    // Every ground cell under the wood, a gale or not: no sky, no turn.
    for x in -9..=9 {
        for z in -9..=9 {
            let cell = at((x, 0, z));
            if world.get_block(cell.0, cell.1, cell.2) != block::AIR {
                continue;
            }
            assert!(!crate::power::windmill_is_exposed(&world, cell, &registry), "{cell:?} is under the leaves");
        }
    }
    // A turbine set on the treetops: open sky, open sides.
    let top = at((3, 8, 2));
    assert_eq!(world.get_block(top.0, top.1 - 1, top.2), block::OAK_LEAVES, "it stands on the canopy");
    world.set_block(top.0, top.1, top.2, block::WINDMILL);
    assert!(crate::power::windmill_is_exposed(&world, top, &registry));
    // On a clear day it starts from rest at every moment of the gust cycle, so the lesson never fails.
    for tick in (0..200_000u64).step_by(37) {
        assert!(
            crate::power::windmill_turns(&world, top, clear_wind(tick), false, &registry),
            "a still turbine above the trees starts at tick {tick}"
        );
    }
    // The canopy top is the lowest it can stand above the leaves: the floor of the lesson.
    let lowest = crate::wind::with_altitude(crate::wind::WindSample { speed: 0.10, direction: 0 }, top.1);
    assert!(lowest.speed >= crate::power::WINDMILL_START, "base breeze 0.10 plus height clears the start");
}

#[test]
fn out_in_the_open_at_ground_level_a_wind_turbine_turns_most_of_the_time_but_not_always() {
    // The honest half of the lesson: on flat ground with no shelter the breeze plus 18 blocks above sea
    // level turns a turbine most of the time, and a lull can still stop it. So the help text says the
    // wood's leaves are what stop it, and that out in the open it "can stop in a lull", never "won't turn".
    let mut world = World::new();
    let registry = block::BlockRegistry::new();
    let cell = (40, FLOOR + 1, 40);
    world.set_block(cell.0, FLOOR, cell.2, block::GRASS);
    world.set_block(cell.0, cell.1, cell.2, block::WINDMILL);
    let ticks: Vec<u64> = (0..200_000u64).step_by(37).collect();
    let turns = ticks.iter().filter(|&&t| crate::power::windmill_turns(&world, cell, clear_wind(t), false, &registry)).count();
    assert!(turns * 2 > ticks.len() && turns < ticks.len(), "{turns} of {} samples turn at ground level", ticks.len());
}
