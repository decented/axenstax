//! Go home from the output chest before repairing either crossing.

use super::*;
use crate::camera::Camera;
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;

/// Steer the same Survival body from the quarry floor to the fire. A test
/// of standing positions alone misses a lip that needs a running jump.
pub(super) fn walk(h: &TestHost, p: &mut Player, towards: Cell, climb: bool) {
    let target = feet(towards);
    let mut camera = Camera::new(p.eye_pos(), 4.0 / 3.0);
    for _ in 0..160 {
        let delta = target - p.pos;
        let moving = delta.x.hypot(delta.z) > 0.26;
        if !moving && p.on_ground && p.velocity.length() < 0.01 {
            assert!(
                (p.pos.y - target.y).abs() < 0.01,
                "wrong level at {towards:?}"
            );
            return;
        }
        camera.yaw = (-delta.x).atan2(-delta.z);
        let intent = PlayerIntent {
            move_forward: if moving { 1.0 } else { 0.0 },
            jump_held: climb && delta.y > 0.5,
            ..Default::default()
        };
        p.tick(
            &intent,
            &camera,
            h.world(),
            &h.server.registry,
            PlayMode::Survival,
        );
        assert!(!p.in_water, "wet feet at {:?}", p.pos);
        if !climb {
            assert!(p.fall_distance < 1.1, "a drop at {:?}", p.pos);
        }
    }
    panic!("stuck at {:?} on the way to {towards:?}", p.pos);
}

#[test]
fn from_the_working_mill_the_east_bank_leads_home_without_another_jump() {
    let mut h = start();
    open_mill(&mut h);
    let foot = (11, -1, 17);
    can_aim(&h, foot, OUTPUT);
    let mut p = Player::new(feet(foot));
    walk(&h, &mut p, (11, 2, 12), true);
    for at in [
        // Step down in front of the loading bay. At x13 the upright
        // fills the end of the high platform.
        (12, 2, 12),
        (12, 1, 10),
        (13, 1, 9),
        (13, 1, 6),
        (10, 1, 3),
        (8, 1, 3),
        (8, 1, 2),
        (1, 1, 2),
        (1, 1, 1),
        (-4, 1, 1),
    ] {
        walk(&h, &mut p, at, false);
    }
    can_aim(&h, (-4, 1, 1), FIRE);
    assert_eq!(read(h.world(), (1, 0, 7)), block::AIR);
    assert_eq!(read(h.world(), (-9, -1, 8)), block::AIR);
    assert_eq!(
        h.world().chest_at(cell(STORE)).unwrap().slots[0],
        Some(ItemStack::new_block(block::OAK_PLANKS, 10))
    );
}

#[test]
fn one_quarry_bay_shelters_two_and_the_other_opens_onto_the_pool_steps() {
    let mut h = start();
    // The original lights should still reach the path under the roof
    // and the gap between the broken uprights with the wheel stopped.
    crate::lighting::propagate_block_light_from(
        &mut h.server.world,
        [(11, 5, 13), (3, 2, 9), (-2, 3, 1)].map(cell),
        &h.server.registry,
    );
    let w = h.world();
    let r = &h.server.registry;
    let standing = |at| {
        assert!(
            spawn_safety::can_stand_exactly(w, r, feet(at)),
            "no footing at {at:?}"
        )
    };
    for n in 6..=11 {
        let first = if n == 7 || n == 8 { 13 } else { 12 };
        for x in first..=first + 1 {
            let at = (x, 1, n);
            standing(at);
            let eye = Player::new(feet(at)).eye_pos();
            let roof = n == 9 || n == 10;
            assert_eq!(crate::rain::exposed(w, r, eye), !roof, "rain at {at:?}");
            let (wx, wy, wz) = cell(at);
            assert!(w.block_light_at(wx, wy, wz) > 0, "unlit tread at {at:?}");
        }
    }
    for x in [11, 14] {
        for n in [6, 9] {
            assert_eq!(read(w, (x, 1, n)), block::LIMESTONE);
            assert_eq!(
                read(w, (x, 4, n)),
                if n == 9 { block::SLATE } else { block::AIR }
            );
        }
    }
    for at in [(11, -2, 7), (12, -1, 7), (12, 0, 8), (12, 1, 9)] {
        standing(at);
        assert_eq!(read(w, (at.0, at.1 - 1, at.2)), block::LIMESTONE);
    }
    assert_eq!(read(w, (11, -2, 8)), block::PAPYRUS_STAGE_3);
    for n in 6..=8 {
        let (x, y, z) = cell((10, -3, n));
        assert!(h.server.water.is_source(x, y, z));
    }
}
