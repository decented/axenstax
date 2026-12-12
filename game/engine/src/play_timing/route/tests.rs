use super::*;
use crate::play_timing::PlayTiming;
use web_time::Instant;

#[test]
fn nearest_ranks_are_observed_samples_even_with_outliers() {
    let mut samples: Vec<u64> = (1..=101).rev().collect();
    samples[0] = 800;
    let result = Summary::new(&mut samples);
    assert_eq!(result.count, 101);
    assert_eq!(result.p95, Some(96));
    assert_eq!(result.p99, Some(100));
    assert_eq!(result.worst, Some(800));
    assert_eq!(Summary::new(&mut [17]).p99, Some(17));
    assert_eq!(Summary::new(&mut []).p95, None);
}

#[test]
fn route_keeps_full_stall_times_in_order_beyond_the_f3_window() {
    let mut timing = PlayTiming::default();
    timing.route.start();
    let mut now = Instant::now();
    timing.frame(now);
    for ns in [STALL_NS, STALL_NS + 1, 1_200_000_000, STALL_NS - 1] {
        now += Duration::from_nanos(ns);
        timing.frame(now);
    }
    for _ in 0..400 {
        now += Duration::from_millis(10);
        timing.frame(now);
    }
    assert_eq!(timing.samples().frame_ms_worst, Some(10.0));
    timing.route.interrupt();
    timing.route.inspect();
    let report = timing.route.report.unwrap();
    assert_eq!(report.frames.count, 404);
    assert_eq!(report.frames.p99, Some(10_000_000));
    assert_eq!(report.frames.worst, Some(1_200_000_000));
    assert_eq!(report.stalls.len(), 2);
    assert_eq!(report.stalls[0].frame, 2);
    assert_eq!(report.stalls[0].start_ns, STALL_NS);
    assert_eq!(report.stalls[0].duration_ns, STALL_NS + 1);
    assert_eq!(report.stalls[1].start_ns, STALL_NS * 2 + 1);
    assert_eq!(report.stalls[1].duration_ns, 1_200_000_000);
}

#[test]
fn ten_minute_route_includes_the_last_hitch_and_whole_hosted_ticks() {
    let mut timing = PlayTiming::default();
    let mut now = Instant::now();
    timing.route.start();
    timing.frame(now);
    timing.route.display((2400, 1080), (2400, 1080));
    for tick in 0..12_000 {
        timing.route.display((2400, 1080), (1600, 720));
        let client = Duration::from_millis(3);
        let server = Duration::from_millis(if tick % 50 == 0 { 48 } else { 5 });
        timing.tick(client + server, true);
        now += Duration::from_millis(if tick == 11_999 { 250 } else { 50 });
        timing.frame(now);
    }
    assert!(!timing.route.running());
    timing.reset();
    timing.frame(now + Duration::from_secs(90));
    timing.tick(Duration::from_secs(1), false);
    timing.route.display((1280, 720), (1280, 720));
    timing.route.inspect();
    let report = timing.route.report.unwrap();
    assert_eq!(report.stop, Stop::Complete);
    assert_eq!(report.elapsed_ns, TEN_MINUTES_NS + 200_000_000);
    assert_eq!(report.frames.count, 12_000);
    assert_eq!(report.stalls.len(), 1);
    assert_eq!(report.stalls[0].frame, 12_000);
    assert_eq!(report.stalls[0].duration_ns, 250_000_000);
    assert_eq!(report.ticks.count, 12_000);
    assert_eq!(report.hosted_ticks, report.ticks.count);
    assert_eq!(report.ticks.p95, Some(8_000_000));
    assert_eq!(report.ticks.p99, Some(51_000_000));
    assert_eq!(report.display.unwrap().world, (1600, 720));
    assert_eq!(report.changes, 1);
}

#[test]
fn focus_or_timing_reset_ends_a_partial_run_and_never_bridges_the_gap() {
    let mut timing = PlayTiming::default();
    let start = Instant::now();
    timing.frame(start);
    timing.frame(start + Duration::from_secs(5));
    assert!(timing.route.capture.is_none());
    timing.reset();
    timing.route.start();
    timing.frame(start);
    timing.frame(start + Duration::from_millis(16));
    timing.tick(Duration::from_millis(12), false);
    timing.reset();
    timing.frame(start + Duration::from_secs(800));
    timing.frame(start + Duration::from_secs(820));
    timing.tick(Duration::from_secs(1), true);
    timing.route.inspect();
    let report = timing.route.report.as_ref().unwrap();
    assert_eq!(report.stop, Stop::Interrupted);
    assert_eq!(report.frames.count, 1);
    assert_eq!(report.elapsed_ns, 16_000_000);
    assert_eq!(report.ticks.p99, Some(12_000_000));
    assert_eq!(report.hosted_ticks, 0);
    assert!(report.stalls.is_empty());
    timing.route.start();
    assert!(timing.route.report.is_none());
    assert!(timing.route.running());
}

#[test]
fn sample_caps_stop_an_uncapped_run_without_dropping_the_first_stall() {
    let mut route = Route::default();
    route.start();
    route.frame(Duration::from_millis(200));
    for _ in 0..FRAME_LIMIT + 20 {
        route.frame(Duration::from_micros(100));
    }
    let c = route.capture.as_ref().unwrap();
    assert_eq!(c.stop, Some(Stop::Limit));
    assert_eq!(c.frames.len(), FRAME_LIMIT);
    assert_eq!(c.frames.capacity(), FRAME_LIMIT);
    assert_eq!(c.frames[0], 200_000_000);
    route.start();
    for _ in 0..TICK_LIMIT + 20 {
        route.tick(Duration::from_millis(1), true);
    }
    let c = route.capture.as_ref().unwrap();
    assert_eq!(c.stop, Some(Stop::Limit));
    assert_eq!(c.ticks.len(), TICK_LIMIT);
    assert_eq!(c.ticks.capacity(), TICK_LIMIT);
}
