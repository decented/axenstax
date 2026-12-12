//! Two ways home through Torn Sail. The beach comes from v4 and the
//! alternative to the high walk is a normal, usable wooden trapdoor.

use super::quarry_walk::walk;
use super::*;
use crate::biome::{Biome, SEA_LEVEL};
use crate::camera::Camera;
use crate::millrace::shore::HATCH;
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::strict_doors::{OpenRule, toggle_metas, toggle_preflight};

const HIGH: Cell = (-13, -2, -14);
const LOW: Cell = (-13, -4, -14);
const PIER: Cell = (-18, -2, -14);
const CAST: Cell = (-21, -5, -14);

#[test]
fn torn_sail_keeps_the_generated_beach_and_the_open_sea_within_the_start_budget() {
    let mut h = generated();
    let s = &mut h.server;
    let columns = chunk_stream::spawn_pregen_columns(&s.world, &s.biome_gen);
    let (x, _, z) = cell((-12, 0, -12));
    assert_eq!(s.biome_gen.biome_at(x, z), Biome::Beach);
    // Read the generator's density only. The ocean itself is well beyond
    // the initial columns. No extra terrain is loaded to make this check.
    let (x, _, z) = cell((-80, 0, -16));
    assert!(matches!(s.biome_gen.biome_at(x, z), Biome::Ocean | Biome::DeepOcean));
    for east in -80..=-17 {
        let (x, y, z) = cell((east, -5, -16));
        assert_eq!(y, SEA_LEVEL);
        assert!(s.biome_gen.v3().unwrap().water_at(x, y, z), "land at {east}");
    }
    let sea: Vec<_> = (-23..=-9)
        .flat_map(|x| (-16..=-11).map(move |n| (x, -5, n)))
        .map(|at| (at, read(&s.world, at)))
        .collect();
    assert_eq!(read(&s.world, CAST), block::WATER);
    assert_eq!(read(&s.world, (-13, -5, -14)), block::SAND);
    s.world.track_edited_columns();
    let _ = s.world.take_edited_columns();
    assert!(install(&mut s.world, &mut s.ecs, &s.biome_gen));
    for (at, original) in sea {
        assert_eq!(read(&s.world, at), original, "changed foreshore at {at:?}");
    }
    let edited = s.world.take_edited_columns();
    assert!(!edited.is_empty() && edited.iter().all(|c| columns.contains(c)));
    assert_eq!(read(&s.world, HATCH), block::OAK_TRAPDOOR);
    assert!(s.world.places.places.is_empty());
    assert_eq!(s.world.chest_at(cell(STORE)).unwrap().occupied(), 5);
}

#[test]
fn a_closed_hatch_takes_a_walker_from_the_fire_to_a_sheltered_cast_and_back() {
    let h = start();
    let mut p = Player::new(feet((-4, 1, 1)));
    for at in [(-4, 1, 0), (-9, 1, 0), (-9, -2, -4), (-9, -2, -14), PIER] {
        walk(&h, &mut p, at, false);
    }
    let w = h.world();
    let r = &h.server.registry;
    let eye = p.eye_pos();
    let dir = (feet(CAST) + Vec3::Y * 0.5 - eye).normalize();
    assert!(!crate::rain::exposed(w, r, eye));
    assert!(crate::fishing::finds_water(eye, dir, |x, y, z| w.is_water(x, y, z)));
    let cast = crate::raycast::cast_ray_fluid(eye, dir, 8.0, w, r, |_, _| true).unwrap();
    let [x, y, z] = cast.block_pos;
    assert_eq!(cast.block, block::WATER);
    assert_eq!(y, SEA_LEVEL);
    assert!(h.server.water.is_source(x, y, z));

    walk(&h, &mut p, (-9, -2, -14), false);
    walk(&h, &mut p, (-9, -2, -4), false);
    walk(&h, &mut p, (-9, 1, 0), true);
    walk(&h, &mut p, (-4, 1, 0), false);
    walk(&h, &mut p, (-4, 1, 1), false);
    can_aim(&h, (-4, 1, 1), FIRE);
}

/// Exercise the two ordinary toggle paths and share the resulting edit
/// with the archive, chunk push and art review fixtures.
pub(super) fn toggle(w: &mut World) {
    let (x, y, z) = cell(HATCH);
    let at = [x, y, z];
    assert_eq!(read(w, HATCH), block::OAK_TRAPDOOR);
    let local = toggle_metas(w, at, OpenRule::FlipEach);
    assert_eq!(local, toggle_metas(w, at, OpenRule::Canonical));
    assert_eq!(local.len(), 1);
    w.set_meta((x, y, z), local[0].1);
}

pub(super) fn check_open(w: &World) {
    let (x, y, z) = cell(HATCH);
    assert_eq!(read(w, HATCH), block::OAK_TRAPDOOR);
    let m = w.meta_at(x, y, z);
    assert!(crate::block_shape::trapdoor_is_top(m));
    assert!(crate::block_shape::is_open(m));
    assert_eq!(meta::facing(m), Facing::South);
}

fn use_hatch(h: &mut TestHost, p: &Player, direction: Vec3) {
    let target = crate::raycast::cast_ray(p.eye_pos(), direction, 4.5, h.world(), &h.server.registry).unwrap();
    let (x, y, z) = cell(HATCH);
    assert_eq!(target.block_pos, [x, y, z]);
    toggle_preflight(PlayMode::Survival, p.eye_pos(), target.block_pos, None).unwrap();
    toggle(&mut h.server.world);
}

#[test]
fn the_hatch_drops_to_dry_sand_then_closes_over_the_way_back_to_the_grove() {
    let mut h = start();
    let mut p = Player::new(feet(HIGH));
    let camera = Camera::new(p.eye_pos(), 4.0 / 3.0);
    let idle = |p: &mut Player, h: &TestHost| {
        p.tick(
            &PlayerIntent::default(),
            &camera,
            h.world(),
            &h.server.registry,
            PlayMode::Survival,
        );
    };
    idle(&mut p, &h);
    assert!(p.on_ground);
    let standing = |h: &TestHost, at| spawn_safety::can_stand_exactly(h.world(), &h.server.registry, feet(at));
    let exposed = |h: &TestHost| crate::rain::exposed(h.world(), &h.server.registry, Player::new(feet(LOW)).eye_pos());
    assert!(standing(&h, HIGH) && standing(&h, LOW) && !exposed(&h));
    use_hatch(&mut h, &p, Vec3::NEG_Y);
    check_open(h.world());
    assert!(!standing(&h, HIGH) && standing(&h, LOW) && exposed(&h));
    for x in [-14, -12] {
        can_aim(&h, (x, -2, -14), HATCH);
    }
    for _ in 0..16 {
        idle(&mut p, &h);
    }
    assert!(p.on_ground && !p.in_water);
    assert!(p.pos.distance(feet(LOW)) < 0.01);
    let landing = p.pending_landing.take().expect("a real drop");
    assert_eq!(landing.landing_block, block::SAND);
    assert!((landing.fall_distance - 2.0).abs() < 0.01);
    assert_eq!(
        crate::survival::fall_damage(landing.fall_distance, landing.landing_block, Default::default()),
        0
    );
    use_hatch(&mut h, &p, Vec3::Z);
    assert!(standing(&h, HIGH) && standing(&h, LOW) && !exposed(&h));

    for at in [(-13, -4, -11), (-18, -4, -11), (-18, -4, -4)] {
        walk(&h, &mut p, at, false);
    }
    walk(&h, &mut p, (-18, -3, 4), true);
    walk(&h, &mut p, (-12, 1, 4), true);
    walk(&h, &mut p, (-12, 1, 7), false);
    assert_eq!(read(h.world(), (-12, 0, 6)), block::GRASS);
    assert_eq!(read(h.world(), (-9, -1, 8)), block::AIR);
    assert_eq!(read(h.world(), (1, 0, 7)), block::AIR);
}
