//! One optional, uninterrupted run in local memory. Reuse the full frame
//! intervals and logical ticks already measured for F3. Only opening the
//! result in Pause scans samples, after recording has stopped.

use web_time::Duration;

mod panel;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod rehearsal;

const TEN_MINUTES_NS: u64 = 600_000_000_000;
const STALL_NS: u64 = 100_000_000;
// Ten minutes at 400 frames/s, and spare ticks beyond the 20 Hz target.
// Allocate only on Start. Keep the first samples if a limit is reached.
const FRAME_LIMIT: usize = 240_000;
const TICK_LIMIT: usize = 16_000;

#[derive(Default)]
pub(crate) struct Route {
    pub(crate) open: bool,
    stalls_open: bool,
    capture: Option<Capture>,
    report: Option<Report>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Complete,
    Interrupted,
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Display {
    screen: (u32, u32),
    world: (u32, u32),
}

struct Capture {
    frames: Vec<u64>,
    ticks: Vec<u64>,
    hosted_ticks: usize,
    elapsed_ns: u64,
    display: Option<Display>,
    changes: usize,
    stop: Option<Stop>,
}

struct Report {
    frames: Summary,
    ticks: Summary,
    hosted_ticks: usize,
    elapsed_ns: u64,
    display: Option<Display>,
    changes: usize,
    stop: Stop,
    stalls: Vec<Stall>,
}

struct Stall {
    frame: usize,
    start_ns: u64,
    duration_ns: u64,
}

struct Summary {
    count: usize,
    p95: Option<u64>,
    p99: Option<u64>,
    worst: Option<u64>,
}

impl Summary {
    fn new(samples: &mut [u64]) -> Self {
        let count = samples.len();
        let worst = samples.iter().copied().max();
        // Nearest rank. Both selections work in place, so the result is
        // an observed time even in the long tail of an uneven run.
        let mut percentile = |p: usize| {
            let index = (p * count).div_ceil(100).checked_sub(1)?;
            Some(*samples.select_nth_unstable(index).1)
        };
        Self {
            count,
            p95: percentile(95),
            p99: percentile(99),
            worst,
        }
    }
}

fn nanos(elapsed: Duration) -> u64 {
    elapsed.as_nanos().try_into().unwrap_or(u64::MAX)
}

impl Route {
    pub(crate) fn start(&mut self) {
        *self = Self::default();
        self.capture = Some(Capture {
            frames: Vec::with_capacity(FRAME_LIMIT),
            ticks: Vec::with_capacity(TICK_LIMIT),
            hosted_ticks: 0,
            elapsed_ns: 0,
            display: None,
            changes: 0,
            stop: None,
        });
    }

    pub(crate) fn running(&self) -> bool {
        self.capture.as_ref().is_some_and(|c| c.stop.is_none())
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn tick_counts(&self) -> (usize, usize) {
        let c = self.capture.as_ref().expect("active timing run");
        (c.ticks.len(), c.hosted_ticks)
    }

    pub(crate) fn interrupt(&mut self) {
        if let Some(c) = self.capture.as_mut() {
            c.stop.get_or_insert(Stop::Interrupted);
        }
    }

    pub(crate) fn display(&mut self, screen: (u32, u32), world: (u32, u32)) {
        if let Some(c) = self.capture.as_mut().filter(|c| c.stop.is_none()) {
            let display = Display { screen, world };
            if c.display.replace(display).is_some_and(|old| old != display) {
                c.changes += 1;
            }
        }
    }

    pub(super) fn frame(&mut self, elapsed: Duration) {
        let Some(c) = self.capture.as_mut().filter(|c| c.stop.is_none()) else {
            return;
        };
        let ns = nanos(elapsed);
        c.frames.push(ns);
        c.elapsed_ns = c.elapsed_ns.saturating_add(ns);
        // End at the first complete interval across the ten-minute mark.
        // A stall at that boundary must count at its full length.
        if c.elapsed_ns >= TEN_MINUTES_NS {
            c.stop = Some(Stop::Complete);
        } else if c.frames.len() == FRAME_LIMIT {
            c.stop = Some(Stop::Limit);
        }
    }

    pub(super) fn tick(&mut self, elapsed: Duration, hosted: bool) {
        let Some(c) = self.capture.as_mut().filter(|c| c.stop.is_none()) else {
            return;
        };
        c.ticks.push(nanos(elapsed));
        c.hosted_ticks += usize::from(hosted);
        if c.ticks.len() == TICK_LIMIT {
            c.stop = Some(Stop::Limit);
        }
    }

    pub(crate) fn inspect(&mut self) {
        self.open = true;
        self.stalls_open = false;
        let Some(mut c) = self.capture.take() else {
            return;
        };
        // Collect in chronological order before selecting ranks reorders
        // the samples. Strictly over 100 ms means at most 6,000 such frames.
        let mut start_ns = 0u64;
        let mut stalls = Vec::new();
        for (i, &duration_ns) in c.frames.iter().enumerate() {
            if duration_ns > STALL_NS {
                stalls.push(Stall {
                    frame: i + 1,
                    start_ns,
                    duration_ns,
                });
            }
            start_ns = start_ns.saturating_add(duration_ns);
        }
        self.report = Some(Report {
            frames: Summary::new(&mut c.frames),
            ticks: Summary::new(&mut c.ticks),
            hosted_ticks: c.hosted_ticks,
            elapsed_ns: c.elapsed_ns,
            display: c.display,
            changes: c.changes,
            stop: c.stop.unwrap_or(Stop::Interrupted),
            stalls,
        });
    }
}

#[cfg(test)]
mod tests;
