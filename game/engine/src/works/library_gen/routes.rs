//! Walk the Library as a visitor does: in at the door, round the Cornerstone, to the lectern and the cases.

use crate::block::{self, BlockRegistry};
use crate::physics::Player;
use crate::places::state::Cell;
use crate::works::aqueduct::routes::{aim, feet, stand, walk};
use crate::works::def::{self, LIBRARY};
use crate::works::{raise, sockets};
use crate::world::World;

const STONE: Cell = (0, 64, 0);
/// Where a reader stands before the lectern.
const READER: Cell = (0, 64, -2);

fn clearing() -> World {
    let mut w = World::new();
    for x in -13..=13 {
        for z in -11..=11 {
            w.set_block(x, STONE.1 - 1, z, block::GRASS);
        }
    }
    w
}

#[test]
fn both_empty_sockets_are_at_eye_level_beside_the_door_with_a_back_to_aim_at() {
    let r = BlockRegistry::new();
    let mut w = clearing();
    stand(&mut w, LIBRARY, STONE, 1, false);
    let holes = sockets::socket_cells(def::work(LIBRARY).unwrap(), STONE);
    assert_eq!(holes, [(-3, 65, 5), (3, 65, 5)]);
    for (x, y, z) in holes {
        let pos = feet((x, 64, 7));
        assert!(crate::spawn_safety::can_stand_exactly(&w, &r, pos));
        assert_eq!(w.get_block(x, y, z), block::AIR);
        assert_eq!(aim(&w, &r, &Player::new(pos), (x, y, z - 1)), [0, 0, 1]);
    }
}

#[test]
fn a_visitor_walks_in_without_a_jump_and_reads_at_the_lectern_out_of_the_rain() {
    let r = BlockRegistry::new();
    let mut w = clearing();
    stand(&mut w, LIBRARY, STONE, 3, true);
    assert!(crate::support::settle(&mut w, &r).is_empty(), "the lights and the lamp stand on what holds them");
    for x in [-1, 0, 1] {
        let mut p = Player::new(feet((x, 64, 9)));
        assert!(crate::rain::exposed(&w, &r, p.eye_pos()));
        for at in [(x, 64, 3), (2, 64, 3), (2, 64, -2), READER] {
            walk(&w, &r, &mut p, at);
            assert!(!crate::rain::exposed(&w, &r, p.eye_pos()), "a roof over {at:?}");
        }
        aim(&w, &r, &p, (0, 65, -3));
        assert_eq!(w.get_block(0, 65, -3), block::WORK_PLAQUE);
        aim(&w, &r, &p, STONE);
    }
    // The whole room is open to walk, up to both rows of cases and round behind the lectern.
    let mut p = Player::new(feet(READER));
    for at in [(-2, 64, -2), (-5, 64, -2), (-5, 64, 3), (5, 64, 3), (5, 64, -3), (1, 64, -3), (1, 64, -4), (-1, 64, -4)] {
        walk(&w, &r, &mut p, at);
    }
}

#[test]
fn the_roof_leaves_no_hole_and_the_lamp_shows_on_every_side() {
    let r = BlockRegistry::new();
    let mut w = clearing();
    stand(&mut w, LIBRARY, STONE, 3, true);
    for x in -8..=8 {
        for z in -6..=6 {
            assert!((70..84).any(|y| r.is_solid(w.get_block(x, y, z))), "open sky over {x}, {z}");
        }
    }
    let lamp = (0, 78, 0);
    assert_eq!(w.get_block(lamp.0, lamp.1, lamp.2), raise::LAMP_BLOCK);
    for (x, z) in [(2, 0), (-2, 0), (0, 2), (0, -2)] {
        assert_eq!(w.get_block(x, lamp.1, z), block::GLASS);
    }
    let lights = [(-3, 66, 4), (3, 66, 4)];
    for (x, y, z) in lights {
        assert_eq!(w.get_block(x, y, z), block::LANTERN);
    }
    crate::lighting::propagate_block_light_from(&mut w, lights, &r);
    assert!(w.block_light_at(0, 65, -2) > 0, "a reader can see the lectern at night");
}
