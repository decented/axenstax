//! One actual standing point on the quarry walk, across the water to the
//! western trees. Keep the river and bridge exactly as the visitor finds them.
use super::*;
use crate::weather::Weather;

const SUN: u32 = 16_250;
const MOON: u32 = SUN - 12_000;

fn view(hg: &mut HeadlessGame, out: &Path, name: &str, time: u32) -> image::RgbImage {
    hg.state.write_clock(time, 0);
    snap(hg, out, name, Some(((12, 1, 11), (-8, 4, 4))));
    image::open(out.join(format!("{name}.png")))
        .unwrap()
        .to_rgb8()
}

#[test]
#[ignore = "art review, needs a GPU holding the atlas and AXENSTAX_SKY_SHOTS"]
fn game_harness_millrace_sky_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_SKY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir(out).expect("use a fresh output directory");
    let _root = save::WorldsRootGuard::new("millrace-sky");
    let mut hg = boot();
    hg.ticks(2);
    let s = &mut hg.state;
    s.graphics.fov_y = 70.0;
    s.graphics.brightness = 1.0;
    s.graphics.auto_quality = false;
    s.graphics.fog = true;
    s.graphics.particles = crate::graphics_settings::ParticleLevel::Full;
    s.sync_effective_quality();
    s.write_weather(Weather::CLEAR);
    view(&mut hg, out, "01-noon", 12_000);
    let day = view(&mut hg, out, "02-afternoon", SUN);
    view(&mut hg, out, "03-dusk", 17_750);
    let stars = view(&mut hg, out, "04-midnight", 0);
    let moon = view(&mut hg, out, "05-moon", MOON);

    let until = hg.state.tick_counter + 1_200;
    hg.state.write_weather(Weather {
        rain_until: until,
        ..Weather::CLEAR
    });
    for _ in 0..22 {
        hg.state.last_particle_frame = Instant::now() - Duration::from_millis(100);
        hg.tickless_frames(1);
    }
    assert_eq!(hg.state.rain.sky_clarity(), 0.0);
    let rain = view(&mut hg, out, "06-rain", SUN);
    hg.state.graphics.reduce_motion = true;
    let overcast = view(&mut hg, out, "07-night-rain-still", 0);

    // A half-day apart, the two discs must lie over the same landmark.
    // Read the actual sky at the projected light bearing and either side.
    let matrix = hg.state.renderer.player_gpu[0].last_view_proj;
    let light = crate::camera::compute_sun(SUN).0;
    let right = light.cross(Vec3::Y).normalize();
    let red = |img: &image::RgbImage, offset: f32| {
        let clip = matrix * (light + right * offset).extend(0.0);
        let x = (1.0 + clip.x / clip.w) * 0.5 * img.width() as f32;
        let y = (1.0 - clip.y / clip.w) * 0.5 * img.height() as f32;
        img.get_pixel(x as u32, y as u32)[0]
    };
    assert!(red(&day, 0.0) > 235 && red(&day, 0.0) > red(&rain, 0.0).saturating_add(45));
    assert!(red(&moon, -0.023) > 175 && red(&moon, 0.023) < 110);

    // Stars stay over the same points on two clear nightside views while
    // the moon moves. Screen out the skyline and compare to full cover.
    let stable = stars
        .enumerate_pixels()
        .take_while(|(_, y, _)| *y < 120)
        .filter(|&(x, y, p)| {
            let threshold = overcast.get_pixel(x, y)[0].saturating_add(30);
            p[0] > threshold && moon.get_pixel(x, y)[0] > threshold
        })
        .count();
    assert!(stable > 5, "only {stable} clear, stable star pixels");
}
