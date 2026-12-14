//! Timing for a continuous run of play. Menu, loading and pause frames
//! never enter these windows. A hitch has three different consequences:
//! F3 records the whole gap, the governor can ignore it and controls use
//! a bounded step. None of these changes the simulation clock.

use crate::hud_ui::PerfSamples;
use std::collections::VecDeque;
use web_time::{Duration, Instant};

mod route;

const FRAMES: usize = 300;
const TICKS: usize = 100;
const MAX_CONTINUOUS_STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct PlayTiming {
    /// Drive both the tick accumulator and stick rotation with the same
    /// chosen frame instant in real-loop tests, independent of GPU speed.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_now: Option<Instant>,
    last_frame: Option<Instant>,
    frames: VecDeque<Duration>,
    ticks: VecDeque<Duration>,
    pub(crate) route: route::Route,
}

#[derive(Default)]
pub(crate) struct FrameTime {
    pub(crate) controls: f32,
    pub(crate) governor: Option<f32>,
}

fn record(window: &mut VecDeque<Duration>, limit: usize, sample: Duration) {
    if window.len() == limit {
        window.pop_front();
    }
    window.push_back(sample);
}

fn milliseconds(window: &VecDeque<Duration>) -> (Option<f32>, Option<f32>) {
    if window.is_empty() {
        return (None, None);
    }
    let (sum, worst) = window
        .iter()
        .fold((0.0_f64, Duration::ZERO), |(sum, worst), &s| {
            (sum + s.as_secs_f64(), worst.max(s))
        });
    (
        Some((sum * 1000.0 / window.len() as f64) as f32),
        Some(worst.as_secs_f32() * 1000.0),
    )
}

impl PlayTiming {
    pub(crate) fn reset(&mut self) {
        self.route.interrupt();
        self.last_frame = None;
        self.frames.clear();
        self.ticks.clear();
    }

    /// Called once per playing frame, after any frame cap has taken effect.
    pub(crate) fn frame(&mut self, now: Instant) -> FrameTime {
        let Some(prev) = self.last_frame.replace(now) else {
            return FrameTime::default();
        };
        let elapsed = now.saturating_duration_since(prev);
        if elapsed.is_zero() {
            return FrameTime::default();
        }
        record(&mut self.frames, FRAMES, elapsed);
        self.route.frame(elapsed);
        FrameTime {
            controls: elapsed.min(MAX_CONTINUOUS_STEP).as_secs_f32(),
            governor: (elapsed < Duration::from_secs(1)).then_some(elapsed.as_secs_f32()),
        }
    }

    /// Take the very same duration that counts against the catch-up budget.
    pub(crate) fn tick(&mut self, elapsed: Duration, hosted: bool) {
        record(&mut self.ticks, TICKS, elapsed);
        self.route.tick(elapsed, hosted);
    }

    pub(crate) fn samples(&self) -> PerfSamples {
        let (frame_ms_mean, frame_ms_worst) = milliseconds(&self.frames);
        let (tick_ms_mean, tick_ms_worst) = milliseconds(&self.ticks);
        PerfSamples {
            frame_ms_mean,
            frame_ms_worst,
            tick_ms_mean,
            tick_ms_worst,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_is_visible_without_winding_up_controls_or_governor() {
        let mut timing = PlayTiming::default();
        let start = Instant::now();
        assert_eq!(timing.frame(start).controls, 0.0);
        let hitch = timing.frame(start + Duration::from_millis(1200));
        assert_eq!(hitch.controls, 0.1);
        assert_eq!(hitch.governor, None);
        assert_eq!(timing.samples().frame_ms_worst, Some(1200.0));

        // Client, then the host's work, including the final simulation pass.
        let client = Duration::from_millis(3);
        let server = Duration::from_millis(40);
        timing.tick(client + server, true);
        timing.tick(client, false);
        assert_eq!(timing.samples().tick_ms_worst, Some(43.0));
        assert_eq!(timing.samples().tick_ms_mean, Some(23.0));
    }

    #[test]
    fn resume_drops_the_previous_session_and_the_intervening_gap() {
        let mut timing = PlayTiming::default();
        let start = Instant::now();
        timing.frame(start);
        timing.frame(start + Duration::from_millis(80));
        timing.tick(Duration::from_millis(4), false);
        timing.reset();
        let resume = start + Duration::from_secs(15);
        let first = timing.frame(resume);
        assert_eq!(first.controls, 0.0);
        assert_eq!(first.governor, None);
        assert_eq!(timing.samples().frame_ms_mean, None);
        assert_eq!(timing.samples().tick_ms_mean, None);
        let second = timing.frame(resume + Duration::from_millis(20));
        assert_eq!(second.controls, 0.02);
        assert_eq!(second.governor, Some(0.02));
        assert_eq!(timing.samples().frame_ms_mean, Some(20.0));
    }

    #[test]
    fn the_windows_evict_only_the_oldest_sample() {
        let mut timing = PlayTiming::default();
        let mut now = Instant::now();
        timing.frame(now);
        now += Duration::from_secs(2);
        timing.frame(now);
        timing.tick(Duration::from_millis(80), false);
        for _ in 0..FRAMES {
            now += Duration::from_millis(10);
            timing.frame(now);
        }
        for _ in 0..TICKS {
            timing.tick(Duration::from_millis(5), false);
        }
        assert_eq!(timing.samples().frame_ms_worst, Some(10.0));
        assert_eq!(timing.samples().tick_ms_worst, Some(5.0));
    }
}
