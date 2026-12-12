//! Two ways between the bothy and the far rail fork, with neither span repaired.
//! The CPU drill drives Survival physics and the use phase. The optional pictures
//! use the same steering with the real keyboard, game ticks and world exit.

use super::*;
use crate::bloom::{EcoTally, scan};
use crate::camera::Camera;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::path_wear::{self, Foot};
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::test_integration::push_joiner::Joiner;
use crate::use_record;

const BOTHY: Cell = (-4, 1, 0);
const FORK: Cell = (1, 1, 12);
const TURN: Cell = (1, 0, 12);
const TRIPS: u16 = path_wear::FOOTFALLS / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Grove,
    Quarry,
}

pub(super) const WAYS: [Way; 2] = [Way::Grove, Way::Quarry];

impl Way {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Grove => "grove",
            Self::Quarry => "quarry",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Grove => Self::Quarry,
            Self::Quarry => Self::Grove,
        }
    }

    /// In walking order from the bothy. Stop on either side of a climb.
    fn turns(self) -> &'static [Cell] {
        match self {
            Self::Grove => &[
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
            ],
            Self::Quarry => &[
                (1, 1, 0),
                (1, 1, 2),
                (8, 1, 2),
                (8, 1, 3),
                (11, 1, 3),
                (13, 1, 5),
                (13, 1, 9),
                (12, 1, 10),
                (12, 2, 12),
                (6, 2, 12),
                (5, 1, 12),
            ],
        }
    }

    pub(super) fn journey(self) -> impl Iterator<Item = Cell> {
        let out = self.turns();
        let trip = out
            .iter()
            .copied()
            .chain([FORK])
            .chain(out.iter().rev().copied())
            .chain([BOTHY]);
        [(1, 1, 0), BOTHY]
            .into_iter()
            .chain((0..TRIPS).flat_map(move |_| trip.clone()))
    }

    /// One continuous strip and a separate witness towards home. A grass
    /// cell under the far turn is entered only once per round trip.
    fn marks(self) -> [Cell; 5] {
        match self {
            Self::Grove => [(-12, 0, 4), (-12, 0, 5), (-12, 0, 6), (-12, 0, 7), (-9, 0, 2)],
            Self::Quarry => [(8, 1, 12), (9, 1, 12), (10, 1, 12), (11, 1, 12), (6, 0, 2)],
        }
    }

    /// A standing visitor looking down the strip. Also the image sample.
    pub(super) fn view(self) -> (Cell, Cell) {
        match self {
            Self::Grove => ((-12, 1, 2), (-12, 0, 5)),
            Self::Quarry => ((6, 2, 12), (9, 1, 12)),
        }
    }

    /// Two nearby uncovered grass tops, one on the walk and one off.
    fn verge(self) -> (Cell, Cell) {
        match self {
            Self::Grove => ((-9, 0, 2), (-8, 0, 2)),
            Self::Quarry => ((8, 1, 12), (8, -1, 11)),
        }
    }
}

/// Press forward, release to brake and jump only to mount a higher tread.
/// Steering never writes a position, velocity, grounded state or block.
pub(super) fn towards(p: &Player, at: Cell) -> Option<(f32, bool, bool)> {
    assert!(!p.in_water && p.fall_distance < 2.5, "bad footing at {:?}", p.pos);
    let d = feet(at) - p.pos;
    let distance = d.x.hypot(d.z);
    let forward = distance > 0.26 || (p.on_ground && d.y < -0.5 && distance > 0.08);
    if !forward && p.on_ground && p.velocity.length() < 0.01 {
        assert!(d.y.abs() < 0.01, "wrong level at {at:?}, stopped at {:?}", p.pos);
        return None;
    }
    let jump = d.y > 0.5 && distance < 1.2;
    Some(((-d.x).atan2(-d.z), forward, jump))
}

fn count(world: &World, at: Cell) -> u16 {
    let (x, y, z) = cell(at);
    world.path_wear.count([x, y, z])
}

pub(super) fn check_ground(w: &World, r: &BlockRegistry, used: Way) {
    for (way, expect) in [(used, block::WORN_PATH), (used.other(), block::GRASS)] {
        let (from, face) = way.view();
        assert!(spawn_safety::can_stand_exactly(w, r, feet(from)));
        let eye = Player::new(feet(from)).eye_pos();
        let hit = crate::raycast::cast_ray(eye, (feet(face) + Vec3::Y - eye).normalize(), 4.5, w, r)
            .expect("a visible tread");
        let (x, y, z) = cell(face);
        assert_eq!(hit.block_pos, [x, y, z], "view along {way:?}");
        assert_eq!(hit.face_normal, [0, 1, 0]);
        assert_eq!(hit.block, expect);
        for at in way.marks() {
            assert_eq!(read(w, at), expect, "{used:?} playthrough at {at:?}");
            let (x, y, z) = cell(at);
            assert!(!w.is_placed(x, y, z) && !w.is_free_cell(x, y, z));
            assert!(w.author_at(x, y, z).is_none());
            assert!(spawn_safety::can_stand_exactly(w, r, feet(at) + Vec3::Y));
        }
    }
    assert_eq!(read(w, TURN), block::GRASS);
    assert_eq!(read(w, (1, 0, 7)), block::AIR);
    assert_eq!(read(w, (-9, -1, 8)), block::AIR);
    assert_eq!(read(w, (13, 0, 7)), block::LIMESTONE);
    assert_eq!(read(w, (-10, 0, 2)), block::LIMESTONE);
    assert_eq!(read(w, (-12, 0, 3)), block::LIMESTONE);
    assert_eq!(read(w, (-8, 1, 1)), block::CORNFLOWER);
    assert_eq!(read(w, (-4, -2, 12)), block::SAND);
    assert_eq!(read(w, (6, 1, 1)), block::CORNFLOWER);
}

fn walk(w: &mut World, reg: &BlockRegistry, p: &mut Player, way: Way) {
    let mut camera = Camera::new(p.eye_pos(), 4.0 / 3.0);
    let mut clock = 0;
    let mut returns = 0;
    let mut worn = std::collections::BTreeSet::new();
    for dest in way.journey() {
        let mut steps = 0;
        while let Some((yaw, forward, jump)) = towards(p, dest) {
            steps += 1;
            assert!(steps < 160, "stuck at {:?} towards {dest:?}", p.pos);
            camera.yaw = yaw;
            let input = PlayerIntent {
                move_forward: if forward { 1.0 } else { 0.0 },
                jump_held: jump,
                ..Default::default()
            };
            p.tick(&input, &camera, w, reg, PlayMode::Survival);
            let foot = Foot {
                key: 0,
                pos: p.pos,
                on_ground: p.on_ground,
            };
            clock += 1;
            let changes = use_record::phase(w, clock, 0, false, &[foot]);
            for at in use_record::redraw_cells(&changes) {
                assert!(worn.insert(at), "a tread only wears once");
                assert_eq!(w.get_block(at.0, at.1, at.2), block::WORN_PATH);
                assert!(!w.is_placed(at.0, at.1, at.2) && !w.is_free_cell(at.0, at.1, at.2));
                assert!(w.author_at(at.0, at.1, at.2).is_none());
                assert_eq!(path_wear::ground_cell(p.pos), Some([at.0, at.1, at.2]));
                assert!(p.on_ground);
            }
        }
        if dest == FORK {
            returns += 1;
            assert_eq!(count(w, TURN), returns);
            if returns == TRIPS {
                for at in way.marks() {
                    assert_eq!(count(w, at), path_wear::FOOTFALLS - 1, "{at:?}");
                    assert_eq!(read(w, at), block::GRASS);
                }
            }
        }
    }
    assert_eq!(returns, TRIPS);
    for at in way.marks() {
        assert!(worn.contains(&cell(at)));
        assert_eq!(count(w, at), 0);
    }
}

fn ecology(w: &World, r: &BlockRegistry, way: Way) -> EcoTally {
    let mut tally = EcoTally::default();
    let (track, verge) = way.verge();
    for at in [track, verge] {
        let (x, y, z) = cell(at);
        let chunks = scan::RegionChunks::of(w, use_record::region_of(x, z));
        let (u, v) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
        assert_eq!(chunks.top(u, v), Some((y, read(w, at))), "uncovered verge at {at:?}");
        scan::scan_columns(&chunks, None, r, u..=u, v..=v, &mut tally);
    }
    tally
}

/// From the real join spawn to the inspection point, with a server-simulated
/// body. No client block changes or position corrections to guide the walk.
fn visit(hs: &mut HostedServer, first: &mut Joiner, way: Way) {
    let slot = first.slot;
    assert!(hs.server.players[slot].server_simulated);
    let (stand, tread) = way.view();
    for dest in [(1, 1, 0), BOTHY].into_iter().chain(way.turns().iter().copied()) {
        let mut steps = 0;
        while let Some((yaw, forward, jump)) = towards(&hs.server.players[slot].player, dest) {
            let at = hs.server.players[slot].player.pos;
            steps += 1;
            assert!(steps < 160, "visitor stuck at {at} towards {dest:?}");
            let mut input = first.input();
            (input.x, input.y, input.z) = (at.x, at.y, at.z);
            input.yaw = yaw;
            input.move_forward = if forward { 1.0 } else { 0.0 };
            input.jump = jump;
            first.rc.send_input(&input).unwrap();
            hs.tick();
            first.take_in();
        }
        if dest == stand {
            break;
        }
    }
    let p = &hs.server.players[slot].player;
    assert!(p.pos.distance(feet(stand)) < 0.3);
    let eye = p.eye_pos();
    let dir = (feet(tread) + Vec3::Y - eye).normalize();
    let seen = crate::raycast::cast_ray(eye, dir, 4.5, &first.world, &first.registry).unwrap();
    let (x, y, z) = cell(tread);
    assert_eq!(seen.block_pos, [x, y, z]);
    assert_eq!((seen.block, seen.face_normal), (block::WORN_PATH, [0, 1, 0]));
}

#[test]
fn each_way_home_wears_in_its_own_world_and_a_first_visitor_can_read_it_after_restart() {
    let _root = save::WorldsRootGuard::new("millrace-paths");
    for way in WAYS {
        let mut h = start();
        let s = &mut h.server;
        let (mut meta, _) = new_world();
        meta.mobs_enabled = false;
        meta.time_lock = "day".into();
        s.world_name = way.name().into();
        save::save_world_meta(&s.world_name, &meta).unwrap();
        s.pop_secret = meta.pop_secret.unwrap();
        s.world.apply_meta_rules(&meta);
        assert_eq!(s.play_mode, PlayMode::Survival);
        assert!(!s.is_creative);
        s.players[0].spawn_pos = feet(START);
        s.players[0].player = Player::new(feet(START));
        for ground in WAYS.into_iter().flat_map(Way::marks) {
            assert_eq!(read(&s.world, ground), block::GRASS, "original ground at {ground:?}");
        }
        let before = ecology(&s.world, &s.registry, way);
        let work = s.world.total_work;
        walk(&mut s.world, &s.registry, &mut s.players[0].player, way);
        check_ground(&s.world, &s.registry, way);
        let after = ecology(&s.world, &s.registry, way);
        assert_eq!((before.columns, before.paths, before.built), (2, 0, 0));
        assert_eq!((after.columns, after.paths, after.built), (2, 1, 0));
        assert_eq!(after.living_frac(), 1.0);
        assert_eq!(after.eco(0), before.eco(0));
        assert_eq!(s.world.total_work, work);
        assert_eq!(count(&s.world, TURN), TRIPS);
        s.try_save().unwrap();
        drop(h);

        // A fresh authority and first-time visitor, with no old viewer,
        // path counters or block-change stream to help. In-process only.
        let mut hs =
            HostedServer::start(0, way.name().into(), SEED, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
        assert!(hs.server.world.path_wear.is_empty());
        assert_eq!(hs.server.world.total_work, work);
        check_ground(&hs.server.world, &hs.server.registry, way);
        let mut first = Joiner::join_signed(&mut hs, 2, [0x54; 32]);
        first.settle(&mut hs);
        assert!(first.stream_bytes > 0);
        check_ground(&first.world, &first.registry, way);
        visit(&mut hs, &mut first, way);
        assert!(first.world.path_wear.is_empty());
        assert!(first.changes_seen.iter().all(|c| c.new_block != block::WORN_PATH));
    }
}
