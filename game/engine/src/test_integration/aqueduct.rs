//! An unverified home seat can finish the Work with the village and help an unrelated first arrival.
//! The build, the two stone setters, the hold and the saved rows all go through the game.

use super::works_build::{BASE, PLACE, STONE, actor, alive, beats, held, row, run_build, site_world, start_as};
use super::works_keystones::arm;
use crate::block::{self, BlockRegistry};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::places::state::PlaceKey;
use crate::save::{self, WorldsRootGuard};
use crate::works::{
    build, def::AQUEDUCT, irrigation, phase, pick, raise,
    state::{Setter, WorkKey},
};
use crate::world::World;
use glam::Vec3;

const NEIGHBOUR: PlaceKey = PlaceKey::new(12, -12);

fn build_stage(world: &mut World, bag: &mut Inventory, stage: u8, tick: u64) {
    let work = row(world);
    assert_eq!((work.stage, work.step), (stage, 0));
    let quote = build::stage_quote(world, STONE).unwrap();
    assert!(
        quote.iter().all(|(id, _)| matches!(*id, block::SANDSTONE | block::GLASS | block::WALLPAPER_BLUE)),
        "the lively Town can supply the wood and cobblestone {quote:?}"
    );
    let anchor = start_as(world, &actor(1, None), bag, None).unwrap();
    let mut ecs = hecs::World::new();
    run_build(world, &mut ecs, anchor, 400);
    beats(world, tick, 4);
    assert!(world.construction_anchors.is_empty());
    assert!(!irrigation::reaches(world, NEIGHBOUR), "laying the channel alone cannot give water");
}

#[test]
fn one_home_raises_the_aqueduct_and_a_fresh_settlement_keeps_the_gift_after_reopening() {
    let _dir = WorldsRootGuard::new("aqueduct-reopen");
    let _local = crate::persona_bound::bound_as(1, None);
    let mut world = site_world();
    alive(&mut world);
    let receiver = (NEIGHBOUR.cx * 16 + 1, 70, NEIGHBOUR.cz * 16 + 1);
    world.set_block(receiver.0, receiver.1, receiver.2, block::HEARTH);
    world.places.found_hearth(NEIGHBOUR, None, receiver, 0).unwrap();
    assert!(world.places.places[&NEIGHBOUR].members.is_empty());

    let request = pick::Request { id: AQUEDUCT, stone: STONE, owner: None, tick: 400, day: 3 };
    pick::pick(&mut world, &BlockRegistry::new(), &actor(1, None), &request).unwrap();
    let mut bag = Inventory::new();
    let bought = [(block::WORK_KEYSTONE, 2), (block::SANDSTONE, 64), (block::GLASS, 60), (block::WALLPAPER_BLUE, 35)];
    for (slot, (id, n)) in bought.into_iter().enumerate() {
        bag.set_slot(slot, Some(ItemStack::new_block(id, n)));
    }
    build_stage(&mut world, &mut bag, 0, 1_000);
    build_stage(&mut world, &mut bag, 1, 2_000);
    assert_eq!((row(&world).stage, row(&world).step), (1, 1));
    let sockets = [(5, BASE + 2, 10), (11, BASE + 2, 10)];
    assert_eq!(arm(&mut world, 1, sockets[0], &mut bag, None), Some(Ok(Setter::Person(WorkKey::Seat(1)))));
    assert!(arm(&mut world, 1, sockets[1], &mut bag, None).unwrap().is_err());
    assert_eq!(held(&bag, block::WORK_KEYSTONE), 1, "no debit for a refused second setter");
    world.places.places.get_mut(&PLACE).unwrap().day_marked = 4;
    beats(&mut world, 3_000, 1);
    assert_eq!(arm(&mut world, 1, sockets[1], &mut bag, None), Some(Ok(Setter::Hand)));
    beats(&mut world, 3_020, 2);
    build_stage(&mut world, &mut bag, 2, 4_000);
    for (id, _) in bought {
        assert_eq!(held(&bag, id), 0, "the quoted amount of {id} is used exactly once");
    }
    assert_eq!((row(&world).stage, row(&world).step), (2, 1));
    world.places.places.get_mut(&PLACE).unwrap().day_marked = 5;
    beats(&mut world, 5_000, 1);
    let feet = Vec3::new(8.5, BASE as f32, 10.5);
    assert!(raise::hold_local(&mut world, 1, STONE, feet, 5_010, || None));
    let body = raise::SeatBody { seat: 1, feet, alive: true, joined: None };
    phase::run_with(&mut world, 5_020, &[body]);
    let raised = row(&world);
    assert!(!raised.under_way());
    assert_eq!(raised.size, raise::SIZE_LESSER);
    assert_eq!(world.get_block(8, BASE + 9, 10), raise::LAMP_BLOCK);
    assert_eq!(world.get_block(6, BASE + 1, 11), block::WORK_PLAQUE);
    assert!(irrigation::reaches(&world, NEIGHBOUR));
    assert!(!irrigation::reaches(&world, PLACE));
    assert!(world.places.halos.is_empty());
    let inc = world.places.places[&PLACE].incarnation;
    let slots = crate::works_wire::place_works(&world, PLACE, inc, None, None);
    assert!(slots[..3].iter().all(Option::is_none));
    assert_eq!(slots[3].unwrap().state, crate::works_wire::STATE_RAISED_LESSER);
    let slot = crate::player_slot::PlayerSlot::new(0, feet, 1.0);
    save::save_world("valley", &world, &[slot], 42, &[], &[], None, None).unwrap();
    let mut after = World::new();
    save::load_world("valley", &mut after).unwrap();
    after.pace = 2;
    assert_eq!(row(&after), raised);
    assert!(irrigation::reaches(&after, NEIGHBOUR));
    after.set_block(STONE.0, STONE.1, STONE.2, block::AIR);
    assert!(!irrigation::reaches(&after, NEIGHBOUR), "a lost Cornerstone stops giving water");
}
