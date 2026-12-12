//! Standing views, including a matched pair from the same plank.
//! The ordinary load makes the pier and the fixture opens its hatch once.

use super::*;

#[test]
#[ignore = "shore art review, needs a GPU holding the atlas and AXENSTAX_VALLEY_SHOTS"]
fn game_harness_millrace_shore_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_VALLEY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _worlds = save::WorldsRootGuard::new("millrace-shore");
    let mut hg = boot();
    hg.ticks(2);
    hg.state.write_weather(crate::weather::Weather::CLEAR);

    hg.state.write_clock(12_000, 0);
    snap(&mut hg, out, "shore-01-grove", Some(((-13, 1, 4), (-16, 1, -15))));
    snap(&mut hg, out, "shore-02-sleepers", Some(((-9, -2, -5), (-16, 1, -15))));
    snap(&mut hg, out, "shore-02a-sail-beds", Some(((-10, -2, -4), (-13, -3, -7))));
    let hatch = Some(((-11, -2, -14), shore::HATCH));
    snap(&mut hg, out, "shore-03-shut", hatch);
    slipway::toggle(&mut hg.state.world);
    let (x, y, z) = cell(shore::HATCH);
    hg.state.rebuild_chunk_at(x, y, z);
    snap(&mut hg, out, "shore-04-open", hatch);
    hg.state.write_clock(16_250, 0);
    snap(&mut hg, out, "shore-05-cast", Some(((-18, -2, -14), (-24, -3, -14))));
    snap(&mut hg, out, "shore-06-home", Some(((-18, -4, -8), (-13, 1, 5))));
    hg.state.write_clock(22_400, 0);
    snap(&mut hg, out, "shore-07-spar", Some(((-18, -4, -4), (-17, 0, -15))));
}
