//! Test the player's view on the installed terrain. These rays see blocks and the
//! river surface, independently of draw distance, lighting and the art review shots.

use super::*;
use crate::camera::Camera;
use crate::raycast::{RayHit, cast_ray_fluid};

// Checked against the real load in shots::game_harness_millrace_shots.
pub(super) const PITCH: f32 = -0.23;

fn eye(h: &TestHost, from: Cell) -> Vec3 {
    assert!(
        spawn_safety::can_stand_exactly(h.world(), &h.server.registry, feet(from)),
        "no footing at {from:?}"
    );
    crate::physics::Player::new(feet(from)).eye_pos()
}

fn first(h: &TestHost, origin: Vec3, direction: Vec3) -> Option<RayHit> {
    cast_ray_fluid(
        origin,
        direction,
        32.0,
        h.world(),
        &h.server.registry,
        |_, _| true,
    )
}

fn visible(h: &TestHost, from: Cell, at: Cell, height: f32) -> Vec3 {
    let origin = eye(h, from);
    let point = feet(at) + height * Vec3::Y;
    let hit = first(h, origin, point - origin);
    let (x, y, z) = cell(at);
    assert_eq!(
        hit.map(|v| v.block_pos),
        Some([x, y, z]),
        "from {from:?} towards {at:?}"
    );
    point
}

#[test]
fn the_first_view_frames_both_deck_edges_open_water_and_three_landmarks() {
    let h = start();
    let mut camera = Camera::new(eye(&h, START), 4.0 / 3.0);
    camera.pitch = PITCH;
    for at in [
        STORE,
        (-7, 2, 11),
        WHEEL,
        LIGHT,
        (12, 2, 13), // the box at the loading bay, clear of the quarry walk
        (7, 10, 16),
        (1, 0, 6),
        (1, 0, 9),
    ] {
        // On the two cut ends look at the actual walking surface.
        let point = visible(&h, START, at, if at.1 == 0 { 0.99 } else { 0.5 });
        let clip = camera.view_projection_matrix() * point.extend(1.0);
        assert!(
            clip.x.abs().max(clip.y.abs()) < clip.w,
            "{at:?} outside 4:3 view"
        );
    }

    // Looking at the underside of the far deck through the break, the player
    // must see water where a board used to be. Seeing both lips is insufficient
    // as they lined up at the real starting eye height in an earlier layout.
    let through = feet((0, -3, 9)) + Vec3::new(-0.3, 0.9, 0.0);
    let hit = first(&h, camera.position, through - camera.position).expect("river in the break");
    assert_eq!(hit.block, block::WATER);
    assert_eq!(hit.block_pos[0], cell((0, 0, 6)).0, "inside the deck width");

    // Sample a 32 by 24 grid at default FOV. Require water on both sides of
    // the broken deck, with more than a sliver showing on the open east bank.
    let mut water = [0; 2];
    let forward = camera.forward();
    let right = camera.right();
    let up = right.cross(forward);
    let step = (camera.effective_fov_y().to_radians() * 0.5).tan() / 12.0;
    for row in 0..24 {
        for col in 0..32 {
            let dir = forward + step * ((col as f32 - 15.5) * right + (11.5 - row as f32) * up);
            if first(&h, camera.position, dir).is_some_and(|hit| {
                hit.block == block::WATER && hit.block_pos[1] == cell((0, -3, 0)).1
            }) {
                water[usize::from(col >= 16)] += 1;
            }
        }
    }
    assert!(
        water[0] >= 5 && water[1] >= 18,
        "river samples by side {water:?}"
    );
}

#[test]
fn the_quarry_walk_reveals_the_bothy_light_before_the_last_stone_pair() {
    let h = start();
    visible(&h, (11, 2, 12), (11, 2, 9), 0.5);
    visible(&h, (11, 2, 12), (13, 0, 9), 0.99);
    // Match the review shot looking down the road. The closer pair of
    // broken uprights and the distant light must all fit a tablet view.
    let from = (13, 1, 9);
    let mut camera = Camera::new(eye(&h, from), 4.0 / 3.0);
    let towards = (feet((11, 1, 4)) + 0.5 * Vec3::Y - camera.position).normalize();
    camera.yaw = (-towards.x).atan2(-towards.z);
    camera.pitch = towards.y.asin();
    for at in [(11, 1, 6), (14, 2, 6), (-2, 3, 1)] {
        let point = visible(&h, from, at, 0.5);
        let clip = camera.view_projection_matrix() * point.extend(1.0);
        assert!(clip.x.abs().max(clip.y.abs()) < clip.w, "{at:?} outside 4:3 view");
    }
}

#[test]
fn the_approach_reveals_the_breach_the_west_door_and_both_freight_boxes() {
    let h = start();
    for n in -2i32..=6 {
        eye(&h, (1, 1 - n.min(0), n));
    }
    visible(&h, (1, 1, 6), (1, -3, 8), 0.5);
    visible(&h, (1, 1, 6), (1, 0, 9), 0.5);

    // Over the open water from the cut end of the deck, both trunks
    // stand clear. Looking along the old way, see the far jetty cap.
    visible(&h, (1, 1, 6), (-11, 2, 5), 0.5);
    visible(&h, (1, 1, 6), (-13, 2, 8), 0.5);
    visible(&h, (-8, 1, 3), (-9, -1, 10), 0.99);
    visible(&h, (-8, 0, 5), (-9, -1, 10), 0.99);
    visible(&h, (-8, 0, 5), (-8, -3, 8), 0.5);

    // Through the stone wall beside the fire, out to the west bank.
    visible(&h, (-3, 1, 0), (-9, 0, 0), 0.99);
    for x in -9..=0 {
        eye(&h, (x, 1, 0));
    }
    for (x, n) in [(-8, 1), (-9, 1), (-9, 2), (-10, 2), (-11, 2), (-12, 2)] {
        eye(&h, (x, 1, n));
    }
    visible(&h, (-2, 0, 12), (-10, 0, 13), 0.5);
    visible(&h, (6, 2, 12), (12, 2, 13), 0.5);
    visible(&h, (6, 2, 12), WHEEL, 0.5);
}

#[test]
fn the_high_yard_and_fallen_spar_are_both_visible_from_the_bothy_path_and_grove() {
    let h = start();
    for from in [(-9, 1, 0), (-13, 1, 4)] {
        let mut camera = Camera::new(eye(&h, from), 4.0 / 3.0);
        let towards = (feet((-16, 1, -15)) + 0.5 * Vec3::Y - camera.position).normalize();
        camera.yaw = (-towards.x).atan2(-towards.z);
        camera.pitch = towards.y.asin();
        for at in [(-18, 6, -15), (-15, 4, -15), (-15, 3, -15), (-21, -1, -13)] {
            let point = visible(&h, from, at, 0.5);
            let clip = camera.view_projection_matrix() * point.extend(1.0);
            assert!(clip.x.abs().max(clip.y.abs()) < clip.w, "{at:?} outside 4:3 view");
        }
    }
}
