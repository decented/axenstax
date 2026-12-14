//! The Library (Great Work id 3, Spec W §3.7a): begun only in a world that stays on, kept wherever that world
//! is opened, and the room on its shelf in a lively and a quiet place.

use super::works_build::{BASE, PLACE, STONE, actor, alive, beats, held, row, run_build, site_world, start_as};
use super::works_keystones::arm;
use crate::block::{self, BlockRegistry};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::save::{self, WorldsRootGuard};
use crate::works::{
    build,
    def::{self, LIBRARY, LIGHTHOUSE},
    library::{self, Shelf},
    phase, pick, raise,
    site::SiteRefusal,
    state::{SIZE_FULL, Setter, WorkKey},
};
use crate::world::World;
use glam::Vec3;

fn choose(world: &mut World, id: u8) -> Result<usize, pick::PickRefusal> {
    let request = pick::Request { id, stone: STONE, owner: None, tick: 400, day: 3 };
    pick::pick(world, &BlockRegistry::new(), &actor(1, None), &request)
}

fn build_stage(world: &mut World, bag: &mut Inventory, stage: u8, tick: u64) {
    assert_eq!((row(world).stage, row(world).step), (stage, 0));
    let anchor = start_as(world, &actor(1, None), bag, None).unwrap();
    run_build(world, &mut hecs::World::new(), anchor, 800);
    beats(world, tick, 6);
    assert!(world.construction_anchors.is_empty());
    assert_eq!(library::standing(world, PLACE), None, "no shelf before the raising");
}

fn reopened(world: &World) -> World {
    let slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(8.5, BASE as f32, 10.5), 1.0);
    save::save_world("valley", world, &[slot], 42, &[], &[], None, None).unwrap();
    let mut after = World::new();
    save::load_world("valley", &mut after).unwrap();
    after.pace = 2;
    after
}

/// The refusal says why, whatever else is wrong with the site, and only the Library is refused so.
#[test]
fn a_library_is_begun_only_in_a_world_that_stays_on() {
    let mut world = site_world();
    let refused = Err(pick::PickRefusal::Site(SiteRefusal::NeedsAlwaysOn));
    assert_eq!(choose(&mut world, LIBRARY), refused);
    assert!(world.works.is_empty(), "nothing is written");
    let line = SiteRefusal::NeedsAlwaysOn.line();
    assert!(["stays on when its owner is away", "a Keep", "a dedicated server"].iter().all(|w| line.contains(w)), "{line}");
    assert!(line.len() <= crate::works_wire::LINE_LEN, "a joined window cuts nothing off");
    let library = def::work(LIBRARY).unwrap();
    let nobody = crate::authorship::AuthorKey::Local(3);
    let nowhere = (400, 4, 400);
    let check = |w: &World| crate::works::site::check(w, &BlockRegistry::new(), library, nowhere, &nobody);
    assert_eq!(check(&world), Err(SiteRefusal::NeedsAlwaysOn));
    world.works.set_always_on();
    assert_eq!(check(&world), Err(SiteRefusal::HighGround), "in a world that stays on the ordinary rule goes on");
    choose(&mut world, LIBRARY).unwrap();
    assert!(choose(&mut site_world(), LIGHTHOUSE).is_ok(), "the others are begun anywhere");
}

/// One home raises it with the village in a world that stays on. Between stages, and after, that world is opened in an
/// ordinary game.
#[test]
fn a_library_goes_on_and_stands_when_its_world_is_opened_in_an_ordinary_game() {
    let _dir = WorldsRootGuard::new("library-reopen");
    let _local = crate::persona_bound::bound_as(1, None);
    let mut world = site_world();
    world.works.set_always_on();
    alive(&mut world);
    choose(&mut world, LIBRARY).unwrap();
    let mut bag = Inventory::new();
    let dyed = [block::WALLPAPER_RED, block::WALLPAPER_GREEN, block::WALLPAPER_BLUE];
    let bought = [(block::WORK_KEYSTONE, 2), (block::LANTERN, 2), (block::GLASS, 64), (block::GLASS, 64)];
    for (slot, (id, n)) in bought.into_iter().chain(dyed.map(|id| (id, 12))).enumerate() {
        bag.set_slot(slot, Some(ItemStack::new_block(id, n)));
    }
    let priced: Vec<u16> = build::stage_quote(&world, STONE).unwrap().iter().map(|r| r.0).collect();
    assert!(priced.iter().all(|id| dyed.contains(id) || [block::GLASS, block::LANTERN].contains(id)), "the lively Town supplies the rest {priced:?}");
    build_stage(&mut world, &mut bag, 0, 1_000);
    let sockets = [(5, BASE + 1, 13), (11, BASE + 1, 13)];
    assert_eq!(arm(&mut world, 1, sockets[0], &mut bag, None), Some(Ok(Setter::Person(WorkKey::Seat(1)))));
    world.places.places.get_mut(&PLACE).unwrap().day_marked = 4;
    beats(&mut world, 3_000, 1);
    assert_eq!(arm(&mut world, 1, sockets[1], &mut bag, None), Some(Ok(Setter::Hand)));
    beats(&mut world, 3_020, 2);

    let mut world = reopened(&world);
    assert!(!world.works.always_on(), "staying on is the server's to say, never the save's");
    assert_eq!(row(&world).id, LIBRARY, "a Library half built stays");
    alive(&mut world);
    build_stage(&mut world, &mut bag, 1, 4_000);
    build_stage(&mut world, &mut bag, 2, 5_000);
    assert_eq!(held(&bag, block::LANTERN), 0);
    assert_eq!((row(&world).stage, row(&world).step), (2, 1));
    world.places.places.get_mut(&PLACE).unwrap().day_marked = 5;
    beats(&mut world, 6_000, 1);
    let feet = Vec3::new(8.5, BASE as f32, 10.5);
    assert!(raise::hold_local(&mut world, 1, STONE, feet, 6_010, || None));
    phase::run_with(&mut world, 6_020, &[raise::SeatBody { seat: 1, feet, alive: true, joined: None }]);
    let raised = row(&world);
    assert_eq!((raised.under_way(), raised.size), (false, raise::SIZE_LESSER));
    assert_eq!(world.get_block(8, BASE + 14, 8), raise::LAMP_BLOCK);
    assert_eq!(world.get_block(8, BASE + 1, 5), block::WORK_PLAQUE);
    assert_eq!(library::standing(&world, PLACE), Some(Shelf { capacity: 16, alive: true }));
    let slots = crate::works_wire::place_works(&world, PLACE, raised.incarnation, None, None);
    assert_eq!(slots[2].unwrap().state, crate::works_wire::STATE_RAISED_LESSER, "joiners hear of it in slot 2");
    assert!([0, 1, 3].iter().all(|&i| slots[i].is_none()));

    let mut after = reopened(&world);
    assert_eq!(row(&after), raised, "raised, it stands in an ordinary game");
    assert_eq!(library::standing(&after, PLACE).map(|s| s.capacity), Some(16));

    // A quiet place keeps its shelf: only `alive` changes. A full Library has more room.
    after.places.places.get_mut(&PLACE).unwrap().life = 0;
    assert_eq!(library::standing(&after, PLACE), Some(Shelf { capacity: 16, alive: false }));
    assert_eq!(raise::live_gift(&after, PLACE, LIBRARY), None, "the ordinary gift rule would have closed it");
    let at = after.works.at_stone(STONE).unwrap();
    assert!(after.works.grow(at, |r| r.size = SIZE_FULL));
    assert_eq!(library::standing(&after, PLACE), Some(Shelf { capacity: 64, alive: false }));
    after.places.places.get_mut(&PLACE).unwrap().incarnation += 1;
    assert_eq!(library::standing(&after, PLACE), None, "a later place at the key");
    after.places.places.get_mut(&PLACE).unwrap().incarnation -= 1;
    after.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert_eq!(library::standing(&after, PLACE), None, "a lost Cornerstone");
}

/// What the stages ask for: a bound on the parts no place gives free, so a change to the hall is a decision.
#[test]
fn the_library_asks_for_few_dear_blocks() {
    let mut count = std::collections::BTreeMap::<u16, u32>::new();
    for stage in &def::work(LIBRARY).unwrap().stages {
        for c in def::stage_plan(stage.plan.as_deref().unwrap()).unwrap().cells {
            *count.entry(c.block_id).or_default() += 1;
        }
    }
    count.retain(|id, _| crate::places::materials::class_of(*id).is_none());
    let glass = count.remove(&block::GLASS).unwrap();
    assert!((100..=128).contains(&glass), "two stacks of glass at most, {glass}");
    assert_eq!(count.remove(&block::LANTERN), Some(2));
    assert_eq!(count.keys().copied().collect::<Vec<_>>(), [block::WALLPAPER_RED, block::WALLPAPER_BLUE, block::WALLPAPER_GREEN]);
    assert_eq!(count.values().sum::<u32>(), 24, "two dozen books {count:?}");
}
