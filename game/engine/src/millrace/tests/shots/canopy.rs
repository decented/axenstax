//! One fixed view across the old landing. Only the last pair for each
//! preset changes a cell's provenance, in this disposable fixture alone.
use super::*;
use crate::graphics_settings::GraphicsPreset;
use crate::weather::Weather;

const DAY: u64 = crate::sim_clock::DAY_TICKS as u64;
const AUTUMN: u64 = DAY * 7 / 2;
const LEAF: Cell = (-8, 3, 6);

fn picture(hg: &mut HeadlessGame, out: &Path, name: &str, season_tick: u64, time: u32, wet: bool) -> image::RgbImage {
    let s = &mut hg.state;
    // Keep monotonic time, including when comparing autumn back to summer.
    let year = 8 * DAY;
    let tick = (s.tick_counter / year + 1) * year + season_tick;
    s.tick_counter = tick;
    s.write_clock(time, 0);
    s.write_weather(if wet {
        Weather::from_ticks_left(tick, 1200, 0)
    } else {
        Weather::CLEAR
    });
    s.present_ambience(2.1);
    snap(hg, out, name, Some(((1, 1, 6), (-11, 6, 7))));
    let path = out.join(format!("{name}.png"));
    let s = &mut hg.state;
    if wet {
        assert_eq!(s.rain.sky_clarity(), 0.0);
        let view = s.rain.view(0).expect("a wet view");
        let effect = s.rain_effect();
        let vp = crate::screen::ViewportRect {
            x: 0,
            y: 0,
            width: s.renderer.width,
            height: s.renderer.height,
        };
        s.renderer.render_view_to_png(path.to_str().unwrap(), 0, |ctx, _| {
            crate::hud_ui::draw_rain_overlay(ctx, &vp, tick, view, effect);
        });
    } else {
        assert_eq!(s.rain.sky_clarity(), 1.0);
    }
    image::open(path).unwrap().to_rgb8()
}

/// Count warming texels inside the face towards the player. In High a
/// cut-out can legitimately show the changing leaves behind the hedge.
fn warming(hg: &HeadlessGame, a: &image::RgbImage, b: &image::RgbImage) -> usize {
    let matrix = hg.state.renderer.player_gpu[0].last_view_proj;
    let clip = matrix * (feet(LEAF) + Vec3::new(0.5, 0.5, 0.0)).extend(1.0);
    assert!(clip.w > 0.0);
    let x = ((1.0 + clip.x / clip.w) * 0.5 * a.width() as f32) as u32;
    let y = ((1.0 - clip.y / clip.w) * 0.5 * a.height() as f32) as u32;
    let mut warmer = 0;
    for u in x - 12..x + 12 {
        for v in y - 12..y + 12 {
            warmer += usize::from(b.get_pixel(u, v)[0] > a.get_pixel(u, v)[0].saturating_add(5));
        }
    }
    warmer
}

#[test]
#[ignore = "GPU art review with a stock atlas and a fresh AXENSTAX_CANOPY_SHOTS directory"]
fn game_harness_millrace_canopy_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_CANOPY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir(out).expect("use a fresh output directory");
    let _worlds = save::WorldsRootGuard::new("millrace-canopy");
    let mut hg = boot();
    hg.ticks(2);
    let (x, y, z) = cell(LEAF);
    assert_eq!(read(&hg.state.world, LEAF), block::DARK_OAK_LEAVES);
    assert!(!hg.state.world.is_placed(x, y, z));
    for (preset, label) in [(GraphicsPreset::High, "high"), (GraphicsPreset::Low, "low")] {
        let s = &mut hg.state;
        s.graphics.apply_preset(preset);
        s.graphics.auto_quality = false;
        s.graphics.fov_y = 70.0;
        s.graphics.brightness = 1.0;
        s.graphics.reduce_motion = true;
        s.sync_graphics_to_engine();
        assert_eq!(s.registry.leaves_fast(), preset == GraphicsPreset::Low);
        s.process_dirty_meshes(usize::MAX);
        let mut natural = 0;
        for (light, time, wet) in [
            ("day", 12_000, false),
            ("dusk", 17_750, false),
            ("night", 0, false),
            ("rain", 12_000, true),
        ] {
            let summer = picture(&mut hg, out, &format!("{label}-{light}-summer"), 0, time, wet);
            let autumn = picture(&mut hg, out, &format!("{label}-{light}-autumn"), AUTUMN, time, wet);
            if light == "day" {
                natural = warming(&hg, &summer, &autumn);
            }
        }
        picture(
            &mut hg,
            out,
            &format!("{label}-day-winter"),
            11 * DAY / 2,
            12_000,
            false,
        );
        picture(&mut hg, out, &format!("{label}-day-spring"), 7 * DAY, 12_000, false);

        // Pin the exact same leaf as a decoration. Preserve its block,
        // site, neighbours, sky and material.
        hg.state.world.set_placed(x, y, z, true);
        hg.state.rebuild_chunk_at(x, y, z);
        let summer = picture(&mut hg, out, &format!("{label}-placed-summer"), 0, 12_000, false);
        let autumn = picture(&mut hg, out, &format!("{label}-placed-autumn"), AUTUMN, 12_000, false);
        let placed = warming(&hg, &summer, &autumn);
        eprintln!("{label} dark oak, warming samples out of 576: natural {natural}, placed {placed}");
        assert!(
            natural > 300 && placed < natural / 2,
            "check the leaf and its material in {label}"
        );
        hg.state.world.set_placed(x, y, z, false);
        hg.state.rebuild_chunk_at(x, y, z);
    }
}
