use super::*;
use crate::places::state::PlaceKey;
use crate::places_client::Delivery;
use crate::works::state::{Setter, WorkKey};
use crate::works::{def::LIGHTHOUSE, testing};
use ahash::AHashSet;

const STONE: Cell = (8, 96, 8);
const PLACE: PlaceKey = PlaceKey::new(0, 0);
const LAMP: IVec3 = IVec3::new(8, 130, 8);

/// Stand the bundled Plans and take the real last step. A test skips the
/// hours of building and tending, never the raising or the authored glass.
fn raise_at(world: &mut World, stone: Cell, full: bool) {
    let (x, y, z) = stone;
    let def = def::work(LIGHTHOUSE).unwrap();
    for stage in &def.stages {
        let Some(name) = &stage.plan else { continue };
        let [dx, dy, dz] = stage.offset.map(i32::from);
        for c in def::stage_plan(name).unwrap().cells {
            world.set_block(
                x + dx + i32::from(c.rx),
                y + dy + i32::from(c.ry),
                z + dz + i32::from(c.rz),
                c.block_id,
            );
        }
    }
    for (dx, dz) in [(0, -4), (4, 0), (0, 4), (-4, 0)] {
        world.set_block(x + dx, y + 19, z + dz, block::WORK_KEYSTONE);
    }
    world.set_block(x, y, z, block::WORK_STONE);
    let hearth = (x + 7, y, z);
    let (cx, cz) = crate::chunk_stream::column_of_block(hearth.0, hearth.2);
    let key = PlaceKey::new(cx, cz);
    world.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    let mut row = testing::chosen(key, stone);
    row.incarnation = world.places.found_hearth(key, None, hearth, 0).unwrap();
    let p = world.places.places.get_mut(&key).unwrap();
    p.life = 740;
    p.life_known = true;
    p.was_alive = true;
    row.stage = 3;
    row.step = 1;
    row.hands_ready = if full { 2 } else { 3 };
    row.hands_used_keystones = row.hands_ready;
    let mut holders = vec![(WorkKey::Home, None)];
    let second = if full {
        holders.push((testing::person(1), None));
        Setter::Person(testing::person(1))
    } else {
        Setter::Hand
    };
    row.sockets = vec![
        (0, Setter::Person(WorkKey::Home)),
        (1, second),
        (2, Setter::Hand),
        (3, Setter::Hand),
    ];
    let ready = row.hands_ready;
    let at = world.works.pick(row).unwrap();
    let raised = raise::raise(world, at, &holders, ready, 10_000).unwrap();
    assert_eq!(raised.lamp, (x, y + 34, z));
    assert_eq!(raised.size, if full { SIZE_FULL } else { raise::SIZE_LESSER });
}

fn town(full: bool) -> World {
    let mut world = World::new();
    world.pace = 2;
    raise_at(&mut world, STONE, full);
    world
}

fn view(eye: Vec3) -> CameraUniform {
    let mut cam = camera::Camera::new(eye, 4.0 / 3.0);
    let aim = (centre(LAMP) - eye).normalize();
    cam.yaw = (-aim.x).atan2(-aim.z);
    cam.pitch = aim.y.asin();
    CameraUniform::from_camera(&cam)
}

fn road() -> CameraUniform {
    view(centre(LAMP) + Vec3::new(0.0, -33.0, 72.0))
}

fn columns() -> AHashSet<(i32, i32)> {
    (-17..=17).flat_map(|x| (-17..=17).map(move |z| (x, z))).collect()
}

fn draw(world: &World, joined: Option<&RemotePlaces<PlaceView>>, view: &CameraUniform) -> Vec<WireVertex> {
    let registry = BlockRegistry::new();
    let loaded = columns();
    let mut out = Vec::new();
    Scene {
        world,
        registry: &registry,
        joined,
        loaded: &loaded,
    }
    .paint(view, 0.05, 18, |_| true, &mut out);
    out
}

fn peak(v: &[WireVertex]) -> f32 {
    v.iter().map(|p| p.color[3]).fold(0.0, f32::max)
}

#[test]
fn a_steady_lens_on_the_real_outer_panes_from_each_road() {
    let w = town(false);
    for normal in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        let v = view(centre(LAMP) + normal.as_vec3() * 72.0 - Vec3::Y * 33.0);
        let lit = draw(&w, None, &v);
        assert_eq!(lit.len(), 7 * 4 * 6, "seven panes across and four high on {normal:?}");
        assert!(peak(&lit) > 0.9);
        for pane in lit.chunks_exact(6) {
            let mid = (Vec3::from_array(pane[0].position) + Vec3::from_array(pane[2].position)) / 2.0;
            let cell = (mid - normal.as_vec3() * 0.5).floor().as_ivec3();
            assert_eq!(w.get_block(cell.x, cell.y, cell.z), block::GLASS);
        }
    }
    let mut out = draw(&w, None, &road());
    let before = bytemuck::cast_slice::<_, u8>(&out).to_vec();
    let scene = Scene {
        world: &w,
        registry: &BlockRegistry::new(),
        joined: None,
        loaded: &columns(),
    };
    scene.paint(&road(), camera::compute_sun(23000).1, 10, |_| true, &mut out);
    assert_eq!(before.as_slice(), bytemuck::cast_slice::<_, u8>(&out), "no animation");
    scene.paint(&road(), camera::compute_sun(12000).1, 10, |_| true, &mut out);
    assert!(out.is_empty(), "daylight clears the previous draw");
    assert!(
        draw(&w, None, &view(centre(LAMP) + Vec3::Z)).is_empty(),
        "inside the room"
    );
}

#[test]
fn ordinary_fog_and_both_gifts_bound_each_eye() {
    let full = town(true);
    let lesser = town(false);
    let at = |distance: f32| view(centre(LAMP) + Vec3::Z * distance);
    let clear = peak(&draw(&full, None, &at(110.0)));
    let fading = peak(&draw(&full, None, &at(144.0)));
    assert!(clear > 0.9 && fading > 0.35 && fading < 0.6);
    assert!(draw(&full, None, &at(160.0)).is_empty(), "ordinary fog wins");
    assert!(draw(&lesser, None, &at(128.0)).is_empty());
    assert!(peak(&draw(&lesser, None, &at(124.0))) > 0.4);
    let mut far = at(250.0);
    far.fog = camera::fog_disabled();
    assert!(peak(&draw(&full, None, &far)) > 0.65);
    far.camera_pos[2] += 6.0;
    assert!(draw(&full, None, &far).is_empty());
    let mut underwater = road();
    underwater.camera_pos[3] = 1.0;
    assert!(draw(&full, None, &underwater).is_empty());

    let scene = Scene {
        world: &full,
        registry: &BlockRegistry::new(),
        joined: None,
        loaded: &columns(),
    };
    let mut out = Vec::new();
    scene.paint(&road(), 0.05, 2, |_| true, &mut out);
    assert!(out.is_empty(), "a far seat's streamed column is no shortcut");
    scene.paint(&road(), 0.05, 10, |_| false, &mut out);
    assert!(out.is_empty(), "terrain pending its first glass mesh");
}

#[test]
fn a_wall_a_missing_column_or_a_shutter_hides_the_light() {
    let mut w = town(false);
    let mut loaded = columns();
    loaded.remove(&(0, 2));
    let mut out = Vec::new();
    let scene = Scene {
        world: &w,
        registry: &BlockRegistry::new(),
        joined: None,
        loaded: &loaded,
    };
    scene.paint(&road(), 0.05, 10, |_| true, &mut out);
    assert!(out.is_empty(), "not through a hole in the stream");
    for y in 96..=140 {
        w.set_block(8, y, 40, block::STONE);
    }
    assert!(draw(&w, None, &road()).is_empty(), "not through a wall");
    for y in 96..=140 {
        w.set_block(8, y, 40, block::GLASS);
    }
    assert!(peak(&draw(&w, None, &road())) > 0.9, "an ordinary window");
    w.set_block(8, 130, 11, block::AIR);
    assert_eq!(draw(&w, None, &road()).len(), 27 * 6, "no tint on a missing pane");
    for y in 129..=132 {
        for x in 5..=11 {
            w.set_block(x, y, 9, block::STONE);
        }
    }
    assert!(
        draw(&w, None, &road()).is_empty(),
        "the lamp cannot shine through a shutter"
    );
}

#[test]
fn a_guest_needs_a_live_raised_view_and_the_actual_blocks() {
    let mut w = town(false);
    let p = &w.places.places[&PLACE];
    let mut view = crate::places_wire::view_of(p, false);
    view.works = crate::works_wire::place_works(&w, PLACE, p.incarnation, None, None);
    let mut guest = RemotePlaces::default();
    let tell = |seq, v: PlaceView| Delivery {
        seq,
        full: seq == 1,
        views: vec![(PLACE, v.incarnation, v)],
        gone: Vec::new(),
    };
    assert!(
        draw(&w, Some(&guest), &road()).is_empty(),
        "no local fallback while waiting"
    );
    let local = draw(&w, None, &road());
    assert!(!local.is_empty());
    guest.receive(tell(1, view));
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&local),
        bytemuck::cast_slice::<_, u8>(&draw(&w, Some(&guest), &road()))
    );
    let mut pending = view;
    pending.works[0].as_mut().unwrap().state = crate::works_wire::STATE_RAISING;
    guest.receive(tell(2, pending));
    assert!(draw(&w, Some(&guest), &road()).is_empty());
    guest.receive(tell(3, PlaceView { alive: false, ..view }));
    assert!(draw(&w, Some(&guest), &road()).is_empty());
    guest.receive(tell(4, view));
    w.works.clear();
    assert!(draw(&w, None, &road()).is_empty());
    assert!(
        !draw(&w, Some(&guest), &road()).is_empty(),
        "a guest has no local Work rows"
    );
    for (cell, id) in [(LAMP, raise::LAMP_BLOCK), (IVec3::new(8, 96, 8), block::WORK_STONE)] {
        w.set_block(cell.x, cell.y, cell.z, block::AIR);
        assert!(draw(&w, Some(&guest), &road()).is_empty());
        w.set_block(cell.x, cell.y, cell.z, id);
    }
    guest.receive(Delivery {
        seq: 5,
        full: false,
        views: Vec::new(),
        gone: vec![(PLACE, view.incarnation)],
    });
    guest.receive(tell(4, view));
    assert!(
        draw(&w, Some(&guest), &road()).is_empty(),
        "a late view cannot relight a lost Place"
    );
}

#[test]
fn a_lost_or_quiet_place_or_a_new_incarnation_does_not_light_an_old_work() {
    let mut w = town(true);
    w.places.places.get_mut(&PLACE).unwrap().life_known = false;
    assert!(draw(&w, None, &road()).is_empty());
    w.places.places.get_mut(&PLACE).unwrap().life_known = true;
    assert!(!draw(&w, None, &road()).is_empty());
    w.places.places.get_mut(&PLACE).unwrap().incarnation += 1;
    assert!(draw(&w, None, &road()).is_empty());
    w.places.places.get_mut(&PLACE).unwrap().incarnation -= 1;
    w.places.remove_place(PLACE, 0);
    assert!(draw(&w, None, &road()).is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn reload_derives_the_same_light_from_existing_rows_and_blocks() {
    let _root = crate::save::WorldsRootGuard::new("lighthouse-light");
    let w = town(false);
    let expected = draw(&w, None, &road());
    assert!(!expected.is_empty());
    let player = crate::player_slot::PlayerSlot::new(0, Vec3::new(8.5, 96.0, 80.5), 1.0);
    crate::save::save_world("test", &w, &[player], 120, &[], &[], None, None).unwrap();
    let mut reopened = World::new();
    crate::save::load_world("test", &mut reopened).unwrap();
    let restored = draw(&reopened, None, &road());
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&expected),
        bytemuck::cast_slice::<_, u8>(&restored)
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod shots;
