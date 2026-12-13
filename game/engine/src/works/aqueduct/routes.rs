//! Check the real Plans at their working offsets, including the approach from a
//! prepared bank. The review shots use this same Work.

use crate::block::{self, BlockRegistry};
use crate::camera::Camera;
use crate::physics::Player;
use crate::places::state::Cell;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::works::site::SiteRefusal;
use crate::works::{def, raise, site, sockets};
use crate::world::World;
use glam::Vec3;

const STONE: Cell = (0, 64, 0);

pub(in crate::works) fn feet((x, y, z): Cell) -> Vec3 {
    Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5)
}

pub(in crate::works) fn aim(w: &World, r: &BlockRegistry, p: &Player, at: Cell) -> [i32; 3] {
    let eye = p.eye_pos();
    let dir = (feet(at) + Vec3::Y * 0.5 - eye).normalize();
    let hit = crate::raycast::cast_ray(eye, dir, 4.5, w, r).expect("target in reach");
    assert_eq!(hit.block_pos, [at.0, at.1, at.2], "obstructed from {:?}", p.pos);
    hit.face_normal
}

fn bank() -> World {
    let mut w = World::new();
    w.pace = 2;
    for x in -12..=12 {
        for z in -5..=5 {
            w.set_block(x, STONE.1 - 1, z, block::GRASS);
        }
    }
    w
}

#[test]
fn both_extremities_of_the_long_site_and_its_ring_are_checked() {
    let r = BlockRegistry::new();
    let def = def::work(4).unwrap();
    let mut w = bank();
    assert_eq!(site::check_height(def, 63), Err(SiteRefusal::HighGround));
    assert_eq!(site::check_height(def, 244), Err(SiteRefusal::RoomAbove));
    for (x, y, z) in [(10, 75, 3), (-10, 64, -3), (-12, 66, -5), (12, 66, 5)] {
        w.set_block(x, y, z, block::STONE);
        assert_eq!(site::check_ground(&w, &r, def, STONE), Err(SiteRefusal::ClearGround));
        w.set_block(x, y, z, block::AIR);
    }
    w.set_block(-12, 65, -5, block::STONE);
    site::check_ground(&w, &r, def, STONE).unwrap();
}

/// Stand the bundled blocks directly for the walk and pictures. The separate
/// integration test drives construction and raising through the game.
pub(super) fn model(w: &mut World, stone: Cell, finished: bool) {
    stand(w, 4, stone, if finished { 3 } else { 2 }, finished);
}

/// The first `stages` stages of the Work `id` at `stone`, with what its Keystones and its raising set when `finished`.
pub(in crate::works) fn stand(w: &mut World, id: u8, stone: Cell, stages: usize, finished: bool) {
    let (x, y, z) = stone;
    let def = def::work(id).unwrap();
    let at = |[dx, dy, dz]: [i16; 3]| (x + i32::from(dx), y + i32::from(dy), z + i32::from(dz));
    w.set_block(x, y, z, block::WORK_STONE);
    for stage in def.stages.iter().take(stages) {
        let (ox, oy, oz) = at(stage.offset);
        for c in def::stage_plan(stage.plan.as_deref().unwrap()).unwrap().cells {
            w.set_block(
                ox + i32::from(c.rx),
                oy + i32::from(c.ry),
                oz + i32::from(c.rz),
                c.block_id,
            );
        }
    }
    if finished {
        for (sx, sy, sz) in sockets::socket_cells(def, stone) {
            w.set_block(sx, sy, sz, block::WORK_KEYSTONE);
        }
        let (lx, ly, lz) = at(def.lamp);
        w.set_block(lx, ly, lz, raise::LAMP_BLOCK);
        let (px, py, pz) = at(def.plaque);
        w.set_block(px, py, pz, block::WORK_PLAQUE);
    }
}

#[test]
fn both_empty_sockets_have_a_clear_back_to_aim_at_from_the_bank() {
    let r = BlockRegistry::new();
    let mut w = bank();
    model(&mut w, STONE, false);
    let holes = sockets::socket_cells(def::work(4).unwrap(), STONE);
    assert_eq!(holes, [(-3, 66, 2), (3, 66, 2)]);
    for (x, y, z) in holes {
        let pos = feet((x, 64, 5));
        assert!(crate::spawn_safety::can_stand_exactly(&w, &r, pos));
        assert_eq!(w.get_block(x, y, z), block::AIR);
        assert_eq!(w.get_block(x, y - 1, z), block::SANDSTONE);
        assert_eq!(aim(&w, &r, &Player::new(pos), (x, y, z - 1)), [0, 0, 1]);
    }
    model(&mut w, STONE, true);
    for (from, to) in [((0, 64, 2), STONE), ((-2, 64, 5), (-2, 65, 3))] {
        assert!(crate::spawn_safety::can_stand_exactly(&w, &r, feet(from)));
        aim(&w, &r, &Player::new(feet(from)), to);
    }
}

pub(in crate::works) fn walk(w: &World, r: &BlockRegistry, p: &mut Player, to: Cell) {
    let climb = feet(to).y > p.pos.y;
    let mut camera = Camera::new(p.eye_pos(), 4.0 / 3.0);
    for _ in 0..500 {
        let delta = feet(to) - p.pos;
        let moving = delta.x.hypot(delta.z) > 0.26;
        if !moving && p.on_ground && p.velocity.length() < 0.01 {
            assert!(delta.y.abs() < 0.01, "wrong level at {to:?}");
            return;
        }
        camera.yaw = (-delta.x).atan2(-delta.z);
        let intent = PlayerIntent {
            move_forward: if moving { 1.0 } else { 0.0 },
            jump_held: climb && delta.y > 0.5,
            ..Default::default()
        };
        p.tick(&intent, &camera, w, r, PlayMode::Survival);
        assert!(p.fall_distance < 3.0, "drop at {:?}", p.pos);
    }
    panic!("stuck at {:?} on the way to {to:?}", p.pos);
}

#[test]
fn all_three_archways_admit_walkers_and_shelter_them_from_rain() {
    let r = BlockRegistry::new();
    let mut w = bank();
    model(&mut w, STONE, true);
    for x in [-7, -6, -5, -1, 1, 5, 6, 7] {
        let mut p = Player::new(feet((x, 64, 5)));
        assert!(crate::rain::exposed(&w, &r, p.eye_pos()));
        walk(&w, &r, &mut p, (x, 64, 0));
        assert!(!crate::rain::exposed(&w, &r, p.eye_pos()));
        walk(&w, &r, &mut p, (x, 64, -5));
    }
}

#[test]
fn either_flight_leads_to_the_lit_walk_in_survival() {
    let r = BlockRegistry::new();
    let mut w = bank();
    model(&mut w, STONE, true);
    let lamp = (0, 73, 2);
    assert!(crate::support::settle(&mut w, &r).is_empty());
    crate::lighting::propagate_block_light_from(&mut w, [lamp], &r);
    for side in [-1, 1] {
        let mut p = Player::new(feet((12 * side, 64, -3)));
        // Ascend at the back, then cross the glass channel away from its finials.
        for at in [
            (0, 73, -3),
            (0, 73, -2),
            (4 * side, 73, -2),
            (4 * side, 74, 0),
            (4 * side, 73, 2),
            (2 * side, 73, 2),
        ] {
            walk(&w, &r, &mut p, at);
        }
        assert!(w.block_light_at(2 * side, 73, 2) > 0);
        aim(&w, &r, &p, lamp);
    }
}
