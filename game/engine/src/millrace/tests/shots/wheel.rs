use super::*;

/// Keep the camera, light, particles, neighbouring water and every mesh
/// identical. Drive just the presentation clock of the mill in view.
pub(super) fn compare(hg: &mut HeadlessGame, out: &Path) {
    let s = &mut hg.state;
    assert_eq!(read(&s.world, WHEEL), block::WATER_WHEEL_TURNING);
    assert!(s.renderer.has_stock_wheel());
    let time = s.tick_counter;
    let reduce = s.graphics.reduce_motion;
    let mut capture = |name: &str, ticks: u64, still: bool| {
        s.tick_counter = time + ticks;
        s.graphics.reduce_motion = still;
        s.present_ambience(0.25);
        let path = out.join(format!("{name}.png"));
        s.renderer
            .render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
        let image = image::open(path).unwrap();
        image
            .crop_imm(image.width() / 2 - 80, image.height() / 2 - 80, 160, 160)
            .to_rgb8()
    };
    // The built-in wheel has four spokes and eight paddle beats per
    // turn. Two beats repeat both stock faces, including the classic one.
    let stroke = crate::audio::wheel::PADDLE_TICKS as u64;
    let a = capture("06a-stroke", 0, false);
    let b = capture("06b-stroke", stroke / 2, false);
    let next = capture("06c-next", 2 * stroke, false);
    let static_a = capture("06d-reduced", 2 * stroke, true);
    let static_b = capture("06e-reduced", 2 * stroke + stroke / 2, true);
    s.tick_counter = time;
    s.graphics.reduce_motion = reduce;
    s.present_ambience(0.25);
    let changed = a.pixels().zip(b.pixels()).filter(|(p, q)| p != q).count();
    assert!(
        changed > 120 && changed < 160 * 160 / 2,
        "expected a moving paddle face, got {changed} changed pixels"
    );
    assert!(a == next, "two strokes should return to the same picture");
    assert!(
        a != static_a && b != static_a,
        "restore the still face when motion is reduced"
    );
    assert!(
        static_a == static_b,
        "Reduce motion must leave the face still"
    );
    eprintln!("Millrace wheel changed {changed} pixels between strokes");
}
