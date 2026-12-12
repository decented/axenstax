use super::*;
use crate::test_integration::gate_join::build_arch;
use glam::Vec3;

const TOWN: PlaceKey = PlaceKey::new(0, 0);

fn painted(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Rect> {
    use egui::epaint::Shape;
    match shape {
        Shape::Text(t) if t.galley.text().contains(needle) => Some(t.visual_bounding_rect()),
        Shape::Vec(shapes) => shapes.iter().find_map(|s| painted(s, needle)),
        _ => None,
    }
}

#[test]
fn a_station_needs_the_right_work_both_blocks_and_the_same_town() {
    let mut w = World::new();
    let incarnation = w.places.found_hearth(TOWN, None, (1, 80, 1), 0).unwrap();
    let stone = (0, 80, 15);
    let marker = plaque::plaque_cell_of(STATION, stone).unwrap();
    let plaque = WorkTarget::Plaque(marker.into());
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    assert_eq!(stone_for(&w, plaque), None);
    w.set_block(marker.0, marker.1, marker.2, block::WORK_PLAQUE);
    assert_eq!(stone_for(&w, plaque), Some(stone));
    assert_eq!(stone_for(&w, WorkTarget::Stone(stone.into())), Some(stone));
    assert_eq!(stone_for(&w, WorkTarget::Ribbon(marker.into())), None);
    let at = w
        .works
        .pick(state::SavedWork::chosen(STATION, TOWN, incarnation, stone, 0, 0))
        .unwrap();
    assert_eq!(local_station(&w, stone), None);
    assert!(w.works.grow(at, |row| {
        row.finished_day = Some(6);
        row.size = raise::SIZE_LESSER;
        row.raisings = vec![(6, row.size)];
    }));
    assert_eq!(local_station(&w, stone), Some((TOWN, false, raise::SIZE_LESSER)));
    assert_eq!(gates::station_allowance(&w, TOWN), 0);
    let town = w.places.places.get_mut(&TOWN).unwrap();
    town.life_known = true;
    town.life = 800;
    assert_eq!(local_station(&w, stone), Some((TOWN, true, raise::SIZE_LESSER)));
    assert_eq!(gates::station_allowance(&w, TOWN), 2);
    w.places.places.get_mut(&TOWN).unwrap().incarnation += 1;
    assert_eq!(local_station(&w, stone), None);
    w.set_block(stone.0, stone.1, stone.2, block::AIR);
    assert_eq!(stone_for(&w, plaque), None);
}

#[test]
fn only_an_unambiguous_green_end_in_this_town_has_directions() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut w = World::new();
    let arch = build_arch(&mut w, (10, 80, 0));
    let lamp = gates::lamp_cells(&w, arch)[0];
    let feet = Vec3::new(1.5, 80.0, -15.5);
    let green = [(lamp, Look::Green)];
    for (yaw, direction) in [
        (0.0, "to your right"),
        (PI, "to your left"),
        (-FRAC_PI_2, "ahead"),
        (FRAC_PI_2, "behind you"),
    ] {
        let line = nearby_signal(&w, TOWN, &green, feet, yaw, 4).unwrap();
        assert!(line.ends_with(&format!("10 blocks {direction}")), "{line}");
    }
    for look in [Look::Red, Look::Amber] {
        assert!(nearby_signal(&w, TOWN, &[(lamp, look)], feet, 0.0, 4).is_none());
    }
    assert!(nearby_signal(&w, TOWN, &[], feet, 0.0, 4).is_none());
    assert!(nearby_signal(&w, PlaceKey::new(9, 0), &green, feet, 0.0, 4).is_none());
    assert!(nearby_signal(&w, TOWN, &green, feet - Vec3::X * 41.0, 0.0, 4).is_none());
    assert!(nearby_signal(&w, TOWN, &green, feet - Vec3::X * 10.0, 0.0, 0).is_none());
    assert!(nearby_signal(&w, TOWN, &green, feet + Vec3::Y * 4.0, 0.0, 4).is_none());
    // A shared lamp may carry only one look. Even a through line which
    // still passes the game's D11 check need not have a clear way to board.
    for (x, z) in [(12, -16), (10, -17)] {
        w.set_block(x, 80, z, crate::rail::TRACK);
        assert!(gates::layout_valid(&w, arch));
        assert!(nearby_signal(&w, TOWN, &green, feet, 0.0, 4).is_none());
        w.set_block(x, 80, z, block::AIR);
    }
    // The last paint cannot stand in for current loaded track and frame.
    for (x, y, z) in [(10, 80, -4), (11, 82, 0), lamp] {
        let old = w.get_block(x, y, z);
        w.set_block(x, y, z, block::AIR);
        assert!(nearby_signal(&w, TOWN, &green, feet, 0.0, 4).is_none());
        w.set_block(x, y, z, old);
    }
}

#[test]
fn a_station_window_wraps_inside_the_seat_and_done_works_above_the_inset() {
    use crate::works_plaque_ui::{self, PlaqueOutcome};
    // Pixels, scale, left cut-out and bottom navigation bar.
    for (width, height, scale, cut, bar, touch) in [
        (1160, 640, 2.0, 52.0, 40.0, true),
        (1536, 1152, 2.0, 0.0, 48.0, true),
        (720, 1280, 2.0, 0.0, 48.0, true),
        (640, 360, 2.0, 0.0, 0.0, false),
    ] {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, touch);
        ctx.set_pixels_per_point(scale);
        let seat = crate::screen::ViewportRect { x: 0, y: 0, width, height };
        let size = egui::vec2(width as f32, height as f32);
        let usable = egui::Rect::from_min_max(egui::pos2(cut, 0.0), egui::pos2(size.x, size.y - bar));
        let bounds = egui::Rect::from_min_max(usable.min / scale, usable.max / scale);
        let body = plaque::WorkBody {
            name: "The Station".into(),
            finished_day: Some(9),
            size_line: "A full Station.".into(),
            lines: vec!["Laid the hall".into(); 64],
            thanks: Vec::new(),
            offer: None,
            garlands: 0,
            may_garland: true,
        };
        let guide = Guide {
            extra: 4,
            lively: true,
            signal: Some("Green Signal Lamp · 26 blocks behind on your left".into()),
            touch,
        };
        let frame = |events| {
            let mut outcome = PlaqueOutcome::InProgress;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size / scale)),
                safe_area_insets: Some(crate::ui_safe_area::egui_insets(size, usable, scale)),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(raw, |ui| {
                outcome = works_plaque_ui::draw_plaque_ui(ui.ctx(), &seat, 0, &body, None, Some(&guide));
            });
            (out, outcome)
        };
        for _ in 0..6 {
            let _ = frame(vec![]);
        }
        let output = frame(vec![]).0;
        let area = ctx.memory(|m| m.area_rect(egui::Id::new(("work_plaque_window", 0usize)))).unwrap();
        assert!(bounds.contains_rect(area), "{area:?} outside {bounds:?}");
        let label = |needle: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| {
                    let rect = painted(&s.shape, needle)?;
                    assert!(
                        s.clip_rect.expand(1.0).contains_rect(rect),
                        "{needle} clipped on {size:?}: {rect:?} in {:?}",
                        s.clip_rect
                    );
                    Some(rect)
                })
                .unwrap_or_else(|| panic!("missing {needle} at {size:?}"))
        };
        let done = label("Done");
        assert!(bounds.contains_rect(done));
        if touch {
            assert!(label("Boarding").bottom() < done.top());
            if width >= 1536 || height > width {
                assert!(label("tap Place").bottom() < done.top());
                assert!(label("26 blocks behind").bottom() < done.top());
            }
        }
        let pos = done.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame(vec![egui::Event::PointerMoved(pos)]);
        assert_eq!(frame(vec![button(true)]).1, PlaqueOutcome::InProgress);
        assert_eq!(frame(vec![button(false)]).1, PlaqueOutcome::Closed);
    }
}
