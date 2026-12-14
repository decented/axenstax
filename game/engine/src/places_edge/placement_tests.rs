use super::{EXPECT_NONE, EXPECT_ONE, NO_BLOCKS, ONE_BLOCK, placement_note};
use crate::block::{self, BlockId};
use crate::item::ItemStack;
use crate::places::state::{FULL, Place, PlaceKey, PlaceKind, RungState};
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::world::World;
use glam::Vec3;

const KEY: PlaceKey = PlaceKey::new(0, 0);
const UP: [i32; 3] = [0, 1, 0];

fn plenty(world: &mut World, key: PlaceKey) {
    let mut place = Place::new(key, PlaceKind::Hearth, 1);
    place.life_known = true;
    place.life = 800;
    place.rungs[..4].fill(RungState {
        progress: FULL,
        plentiful: true,
    });
    world.places.places.insert(key, place);
}

fn builder(seat: usize, id: BlockId) -> PlayerSlot {
    let mut p = PlayerSlot::new(seat, Vec3::new(78.5, 64.0, 4.5), 1.0);
    p.inventory.set_slot(0, Some(ItemStack::new_block(id, 2)));
    p.hotbar_slot = 0;
    p.target_block = Some([79, 63, 7]);
    p.target_face = UP;
    p
}

fn site() -> (World, Vec<PlayerSlot>) {
    let mut w = World::new();
    w.pace = 2;
    plenty(&mut w, KEY);
    for x in 78..=81 {
        w.set_block(x, 63, 7, block::DIRT);
    }
    (w, vec![builder(0, block::OAK_PLANKS)])
}

fn read(w: &World, players: &[PlayerSlot]) -> Option<&'static str> {
    placement_note(w, players, 0, PlayMode::Survival, None)
}

#[test]
fn either_side_of_a_bridge_end_matches_the_actual_stack_take() {
    for id in [
        block::BIRCH_PLANKS,
        block::OAK_LOG,
        block::COBBLESTONE,
        block::STONE,
        block::IRON_BLOCK,
    ] {
        for (x, face, want) in [(79, [1, 0, 0], ONE_BLOCK), (80, [-1, 0, 0], NO_BLOCKS)] {
            let (mut w, mut players) = site();
            let hit = [x, 64, 7];
            w.set_block(x, 64, 7, block::OAK_PLANKS);
            let mut p = builder(0, id);
            p.target_block = Some(hit);
            p.target_face = face;
            players[0] = p;
            assert_eq!(read(&w, &players), Some(want));
            let p = &mut players[0];
            assert_eq!(p.inventory.hotbar_slot(0).unwrap().count, 2);
            let cell = crate::placement::destination(hit, face);
            let pattern = p.placeable_id_for(crate::hands::Hand::Main);
            let free = crate::places::hooks::free_placement(&w, pattern, cell);
            let (placed, free) =
                crate::places_client::decide_then_take(free, || p.take_placeable_for(crate::hands::Hand::Main));
            assert_eq!(placed, Some(id));
            assert_eq!(free, want == NO_BLOCKS);
            assert_eq!(p.inventory.hotbar_slot(0).unwrap().count, if free { 2 } else { 1 });
        }
    }
}

#[test]
fn corners_and_negative_edges_follow_the_destination_not_the_body() {
    let (mut w, mut players) = site();
    for (x, z, want) in [
        (79, 79, Some(NO_BLOCKS)),
        (80, 79, Some(ONE_BLOCK)),
        (80, 80, None), // touches the Plentiful Place only diagonally
        (8, -64, Some(NO_BLOCKS)),
        (8, -65, Some(ONE_BLOCK)),
        (-64, 7, Some(NO_BLOCKS)),
        (-65, 7, Some(ONE_BLOCK)),
        (-66, 7, None),
        (78, 7, None),
        (81, 7, None),
        (-1, 7, None), // an ordinary internal chunk line
    ] {
        w.set_block(x, 63, z, block::GRASS);
        players[0].player.pos = Vec3::new(x as f32 + 0.5, 64.0, z as f32 - 2.5);
        players[0].target_block = Some([x, 63, z]);
        assert_eq!(read(&w, &players), want, "aimed at {x}, {z}");
    }
}

#[test]
fn equal_benefits_quiet_land_and_absent_authority_are_silent() {
    let (mut w, players) = site();
    let east = PlaceKey::new(9, 0);
    plenty(&mut w, east);
    assert_eq!(read(&w, &players), None);
    w.places.places.get_mut(&east).unwrap().rungs[1] = RungState::default();
    assert_eq!(read(&w, &players), Some(NO_BLOCKS));
    for mode in [PlayMode::Creative, PlayMode::Adventure, PlayMode::Spectator] {
        assert_eq!(placement_note(&w, &players, 0, mode, None), None);
    }
    assert_eq!(placement_note(&w, &players, 0, PlayMode::Survival, Some(&Default::default())), None);
    {
        let _guard = crate::hosted_server::NoLendForTest::on();
        assert_eq!(read(&w, &players), None);
    }
    w.pace = 0;
    assert_eq!(read(&w, &players), None);
    w.pace = 2;
    w.places.places.get_mut(&KEY).unwrap().life = 0;
    assert_eq!(read(&w, &players), None);
    w.places.places.get_mut(&KEY).unwrap().life = 800;
    w.places.places.get_mut(&KEY).unwrap().kind = PlaceKind::Removed;
    assert_eq!(read(&w, &players), None);
}

#[test]
fn a_special_use_an_obstructed_cell_or_no_real_hand_pattern_makes_no_claim() {
    let (mut w, mut players) = site();
    for support in [
        block::CHEST,
        block::COMMONS_SHELF,
        block::OAK_DOOR,
        block::HEARTH,
        block::FURNACE,
        block::CABLE,
    ] {
        w.set_block(79, 63, 7, support);
        assert_eq!(read(&w, &players), None, "support {support}");
    }
    w.set_block(79, 63, 7, block::DIRT);
    for id in [
        block::OAK_DOOR,
        block::LADDER,
        block::BED,
        block::DIRT,
        crate::rail::TRACK,
    ] {
        players[0] = builder(0, id);
        assert_eq!(read(&w, &players), None, "hand {id}");
    }
    players[0].offhand = Some(ItemStack::new_block(block::OAK_PLANKS, 1));
    players[0].inventory.clear();
    assert_eq!(read(&w, &players), None);
    players[0] = builder(0, block::OAK_PLANKS);
    players[0].inventory.hotbar_slot_mut(0).unwrap().count = 0;
    assert_eq!(read(&w, &players), None);
    players[0].inventory.hotbar_slot_mut(0).unwrap().count = 1;
    for id in [block::WATER, block::GRASS] {
        w.set_block(79, 64, 7, id);
        assert_eq!(read(&w, &players), None);
    }
    w.set_block(79, 64, 7, block::AIR);
    assert_eq!(read(&w, &players), Some(NO_BLOCKS));
    players[0].place_cooldown = 1;
    assert_eq!(read(&w, &players), None);
    players[0].place_cooldown = 0;
    players[0].target_block = None;
    assert_eq!(read(&w, &players), None);
}

#[test]
fn seats_have_independent_aim_and_respect_the_same_bodies_and_plots() {
    let (mut w, mut players) = site();
    let mut other = builder(1, block::COBBLESTONE);
    other.player.pos = Vec3::new(80.5, 64.0, 4.5);
    other.target_block = Some([80, 63, 7]);
    players.push(other);
    let read_second = |w: &World, seats: &[PlayerSlot]| placement_note(w, seats, 1, PlayMode::Survival, None);
    assert_eq!(read(&w, &players), Some(NO_BLOCKS));
    assert_eq!(read_second(&w, &players), Some(ONE_BLOCK));
    players[1].player.pos.z = 7.5;
    players[1].player.pos.x = 79.5;
    assert_eq!(read(&w, &players), None);
    players[1].player.pos.z = 4.5;
    w.plots.push(crate::plot::PlotData::from_marker(
        crate::plot::PlotOwner::LocalPlayer(1),
        79,
        64,
        7,
    ));
    assert_eq!(read(&w, &players), None);
    assert_eq!(read_second(&w, &players), Some(ONE_BLOCK));
}

#[test]
fn a_guest_needs_the_hosts_snapshot_and_loses_the_estimate_on_departure() {
    use crate::places_client::RemotePlaces;
    use crate::places_wire::{PlaceGone, PlaceStatePacket, to_delivery, view_of};

    let (mut w, mut players) = site();
    let view = view_of(&w.places.places[&KEY], false);
    assert!(!view.you_are_member);
    let mut places = RemotePlaces::default();
    let guest = |w: &World, players: &[PlayerSlot], told: &RemotePlaces<_>| {
        placement_note(w, players, 0, PlayMode::Survival, Some(told))
    };
    assert_eq!(read(&w, &players), Some(NO_BLOCKS));
    assert_eq!(guest(&w, &players, &places), None, "no fallback to local state");
    w.places.places.clear();
    let packet = |seq| to_delivery(PlaceStatePacket {
        seq, full: true, places: vec![view], gone: vec![],
    });
    places.receive(packet(1));
    assert_eq!(guest(&w, &players, &places), Some(EXPECT_NONE));
    players[0].target_block = Some([80, 63, 7]);
    assert_eq!(guest(&w, &players, &places), Some(EXPECT_ONE));
    assert_eq!(players[0].inventory.hotbar_slot(0).unwrap().count, 2);
    players[0].target_block = Some([81, 63, 7]);
    assert_eq!(guest(&w, &players, &places), None, "away from the boundary");
    players[0].target_block = Some([79, 63, 7]);
    places.receive(to_delivery(PlaceStatePacket {
        seq: 2, full: false, places: vec![],
        gone: vec![PlaceGone { cx: view.cx, cz: view.cz, incarnation: view.incarnation }],
    }));
    assert_eq!(guest(&w, &players, &places), None, "the host withdrew this place");
    places.receive(packet(1));
    assert_eq!(guest(&w, &players, &places), None, "a delayed packet cannot restore it");
    places.clear();
    assert_eq!(guest(&w, &players, &places), None);
    places.receive(packet(1));
    assert_eq!(guest(&w, &players, &places), Some(EXPECT_NONE));
    places.clear();
    assert_eq!(guest(&w, &players, &places), None, "never carry a price through a rejoin");
}

#[test]
fn cost_words_stay_clear_of_the_crosshair_cutouts_and_touch_buttons() {
    crate::hud_ui::aim::assert_legible(&[NO_BLOCKS, ONE_BLOCK, EXPECT_NONE, EXPECT_ONE].map(str::to_owned));
}
