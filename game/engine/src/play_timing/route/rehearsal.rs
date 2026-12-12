//! The offline rehearsal times GPU completions independently. Keep the
//! Performance panel's tick measurements, sample limits and nearest ranks.
//! Do no sorting, conversion or printing until the last frame is complete.

use super::{Duration, Route, STALL_NS, Stop, Summary, nanos};
use serde_json::{Value, json};

fn millis(ns: u64) -> f64 {
    ns as f64 / 1_000_000.0
}

fn distribution(mut times: Vec<u64>) -> Value {
    let s = Summary::new(&mut times);
    json!({
        "n": s.count, "p95_ms": s.p95.map(millis),
        "p99_ms": s.p99.map(millis), "worst_ms": s.worst.map(millis),
        "over_100_ms": times.iter().filter(|&&ns| ns > STALL_NS).count()
    })
}

fn interval(samples: &[(Duration, Duration)], ticks: &[u64]) -> Value {
    let ns: u64 = samples.iter().map(|&(frame, _)| nanos(frame)).sum();
    assert!(ns > 0 && !ticks.is_empty(), "empty rehearsal leg");
    let seconds = ns as f64 / 1e9;
    json!({
        "seconds": seconds,
        "frames": distribution(samples.iter().map(|&(frame,_)| nanos(frame)).collect()),
        "wait": distribution(samples.iter().map(|&(_,wait)| nanos(wait)).collect()),
        "ticks": distribution(ticks.to_vec()),
        "ticks_per_second": ticks.len() as f64 / seconds,
    })
}

impl Route {
    /// Each pair in ends closes a leg at its actual last frame and tick.
    /// A stall that runs across the boundary belongs wholly to that leg.
    pub(crate) fn rehearsal_report(&mut self, samples: &[(Duration, Duration)], ends: [(usize, usize); 3]) -> Value {
        let c = self.capture.take().expect("the live tick recorder");
        assert!(
            matches!(c.stop, None | Some(Stop::Complete)),
            "capture stopped early: {:?}",
            c.stop
        );
        assert_eq!(c.hosted_ticks, c.ticks.len(), "missing local server tick");
        assert_eq!(c.changes, 0, "display changed mid-run");
        let display = c.display.expect("recorded display");
        // The live frame clock has no interval yet on its first frame.
        assert_eq!(c.frames.len() + 1, samples.len(), "gaps in the live frame clock");
        assert_eq!(ends[2], (samples.len(), c.ticks.len()));
        let mut report = json!({
            "screen_px":display.screen, "world_px":display.world,
            "scale_changes":c.changes, "local_server_ticks":c.hosted_ticks,
            "total": interval(samples, &c.ticks),
            "live_frame_intervals": distribution(c.frames),
        });
        let mut stalls = Vec::new();
        let mut start_ns = 0;
        let (mut frame, mut tick) = (0, 0);
        for (name, (f, t)) in ["rain", "build", "cart"].into_iter().zip(ends) {
            report[name] = interval(&samples[frame..f], &c.ticks[tick..t]);
            for (i, &(wall, wait)) in samples[frame..f].iter().enumerate() {
                let ns = nanos(wall);
                if ns > STALL_NS {
                    stalls.push(json!({
                        "frame": frame+i+1, "leg":name, "start_ms":millis(start_ns),
                        "frame_ms":millis(ns), "wait_ms":millis(nanos(wait))
                    }));
                }
                start_ns += ns;
            }
            (frame, tick) = (f, t);
        }
        report["stalls"] = Value::Array(stalls);
        report
    }
}

#[test]
fn rehearsal_keeps_crossing_frames_and_the_last_tick_in_the_right_leg() {
    let mut route = Route::default();
    route.start();
    route.display((1920, 1080), (1920, 1080));
    let ms = Duration::from_millis;
    let samples = [(ms(100), ms(2)), (ms(111), ms(3)), (ms(12), ms(8)), (ms(304), ms(92))];
    for (i, &(frame, _)) in samples.iter().enumerate() {
        if i > 0 {
            route.frame(samples[i - 1].0);
        }
        route.tick(frame / 2, true);
    }
    let report = route.rehearsal_report(&samples, [(2, 2), (3, 3), (4, 4)]);
    assert_eq!(report["total"]["frames"]["over_100_ms"], 2);
    assert_eq!(report["stalls"][0]["frame"], 2);
    assert_eq!(report["stalls"][0]["leg"], "rain");
    assert_eq!(report["stalls"][1]["start_ms"], 223.0);
    assert_eq!(report["stalls"][1]["leg"], "cart");
    assert_eq!(report["build"]["wait"]["worst_ms"], 8.0);
    assert_eq!(report["cart"]["ticks"]["p99_ms"], 152.0);
    assert_eq!(report["total"]["frames"]["p95_ms"], 304.0);
    assert_eq!(report["live_frame_intervals"]["n"], 3);
    assert_eq!(report["local_server_ticks"], 4);
}
