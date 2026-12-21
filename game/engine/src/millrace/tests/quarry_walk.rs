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

fn walk_home_from_mill(h: &TestHost, p: &mut Player) {
    walk(h, p, (11, 2, 12), true);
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
        walk(h, p, at, false);
    }
}

#[test]
fn from_the_working_mill_the_east_bank_leads_home_without_another_jump() {
    let mut h = start();
    open_mill(&mut h);
    let foot = (11, -1, 17);
    can_aim(&h, foot, OUTPUT);
    let mut p = Player::new(feet(foot));
    walk_home_from_mill(&h, &mut p);
    can_aim(&h, (-4, 1, 1), FIRE);
    assert_eq!(read(h.world(), (1, 0, 7)), block::AIR);
    assert_eq!(read(h.world(), (-9, -1, 8)), block::AIR);
    assert_eq!(
        h.world().chest_at(cell(STORE)).unwrap().slots[0],
        Some(ItemStack::new_block(block::OAK_PLANKS, 10))
    );
}

#[test]
fn a_newcomer_can_walk_from_the_bothy_round_the_grove_to_the_mill_and_home() {
    let mut h = start();
    let mut p = Player::new(feet(START));
    let aim = |h: &TestHost, p: &Player, at: Cell| {
        let eye = p.eye_pos();
        let direction = (feet(at) + 0.5 * Vec3::Y - eye).normalize();
        let (x, y, z) = cell(at);
        let hit = crate::raycast::cast_ray(eye, direction, 4.5, h.world(), &h.server.registry);
        assert_eq!(hit.map(|hit| hit.block_pos), Some([x, y, z]), "aim at {at:?} from {:?}", p.pos);
    };

    for at in [(1, 2, -1), (1, 1, 0), (-2, 1, 1)] {
        walk(&h, &mut p, at, false);
    }
    aim(&h, &p, STORE);
    walk(&h, &mut p, (-4, 1, 1), false);
    aim(&h, &p, FIRE);
    assert!(h.world().campfire_at(cell(FIRE)).unwrap().is_lit());

    // Go through the west passage and around the grove and landing. Follow the
    // far road round the back of the race, clear of the water and its stopper.
    for at in [
        (-4, 1, 0),
        (-9, 1, 0),
        (-9, 1, 2),
        (-12, 1, 2),
        (-12, 1, 7),
        (-12, 0, 9),
        (-12, 1, 10),
        (-12, 0, 12),
        (-6, 0, 12),
        (-2, 0, 12),
        (-1, 1, 12),
        (3, 1, 12),
        (3, 1, 20),
        (4, 2, 20),
        (6, 2, 20),
        (6, 3, 19),
    ] {
        // The old landing cuts below the road. Climb back out even
        // though both ends of that stretch are at the same level.
        let climb = at == (-2, 0, 12) || feet(at).y > p.pos.y + 0.5;
        walk(&h, &mut p, at, climb);
    }
    aim(&h, &p, STOPPER);
    // The fixture opens the spring with the supplies from the bothy. The
    // walking body stays above the headrace while the real mill runs.
    open_mill(&mut h);

    for at in [
        (6, 2, 20),
        (13, 2, 20),
        (13, 2, 15),
        (12, 1, 15),
        (11, 1, 15),
        (11, 0, 16),
        (11, -1, 17),
    ] {
        walk(&h, &mut p, at, false);
    }
    for n in 14..=17 {
        assert_eq!(read(h.world(), (11, 15 - n, n)), block::LIMESTONE);
    }
    aim(&h, &p, OUTPUT);
    assert_eq!(
        h.world().chest_at(cell(OUTPUT)).unwrap().slots[0],
        Some(ItemStack::new_block(block::COBBLESTONE, 1))
    );

    walk_home_from_mill(&h, &mut p);
    aim(&h, &p, FIRE);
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
