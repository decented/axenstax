//! Local output for the opt-in hosted workload. No background sampler.
use crate::hosted_server::HostedServer;
use std::path::Path;
use std::time::{Duration, Instant};

const HZ: usize = 20;
pub(super) const MINUTE: usize = 60 * HZ;
const BUDGET: Duration = Duration::from_millis(50);
const MAX_TICKS: usize = 8 * 60 * MINUTE;

#[derive(Clone, Copy, Debug)]
pub(super) struct Config {
    ticks: usize,
    paced: bool,
}

impl Config {
    pub(super) fn read() -> Self {
        let seconds = std::env::var_os("AXENSTAX_SOAK_SECONDS");
        let mut config = Self::parse(
            seconds
                .as_ref()
                .map(|s| s.to_str().expect("duration in seconds")),
        )
        .expect("omit AXENSTAX_SOAK_SECONDS for smoke or set 15..28800 whole seconds");
        if std::env::var("AXENSTAX_SOAK_UNPACED").as_deref() == Ok("1") {
            config.paced = false;
        }
        config
    }

    fn parse(seconds: Option<&str>) -> Option<Self> {
        match seconds {
            None => Some(Self {
                ticks: 240,
                paced: false,
            }),
            Some(raw) => {
                let s: usize = raw.parse().ok()?;
                if !(15..=MAX_TICKS / HZ).contains(&s) {
                    return None;
                }
                Some(Self {
                    ticks: s * HZ,
                    paced: true,
                })
            }
        }
    }
}

// Aggregate the live slots after each hosted tick. Outbox bytes and packets
// in flight have different units. Never add them to get a single queue size.
const GAUGES: [&str; 6] = [
    "state_B",
    "unacked_chunks",
    "edits",
    "inputs",
    "inbound",
    "columns",
];
type Sample = [usize; GAUGES.len()];

fn sample(hs: &HostedServer) -> Sample {
    let mut row = [0; GAUGES.len()];
    for (slot, p) in hs.server.players.iter().enumerate() {
        if !p.connected {
            continue;
        }
        row[0] += hs.queued_state_bytes(slot);
        let pushes = hs.chunk_push_for_test(slot);
        row[1] += (pushes.pushed() - pushes.acked()) as usize;
        row[2] += hs.edit_queue_len_for_test(slot);
        row[3] += p.intent_queue.len() + usize::from(p.pending_intent.is_some());
        row[4] += hs.inbound_len_for_test(slot);
    }
    row[5] = hs.server.loaded_columns.len();
    row
}

#[derive(Default)]
struct Misses {
    count: usize,
    first: Option<(usize, Duration)>,
}

impl Misses {
    fn note(&mut self, tick: usize, elapsed: Duration) {
        if elapsed > BUDGET {
            self.count += 1;
            self.first.get_or_insert((tick, elapsed));
        }
    }
}

pub(super) struct Run {
    config: Config,
    start: Instant,
    cycle: Instant,
    // 8 bytes per observation, at most 576,004 observations including a
    // reconnect that crosses the end of the run. Sort only after stopping.
    ticks_ns: Vec<u64>,
    first: Sample,
    latest: Sample,
    peak: Sample,
    ticks_over: Misses,
    work_over: Misses,
    deadlines_missed: usize,
    first_late: Option<usize>,
    saves: usize,
    write: Duration,
    worst_write: Duration,
}

impl Run {
    pub(super) fn start(config: Config, hs: &HostedServer) -> Self {
        let first = sample(hs);
        let ticks_ns = Vec::with_capacity(config.ticks + 4);
        let start = Instant::now();
        Self {
            config,
            start,
            cycle: start,
            ticks_ns,
            first,
            latest: first,
            peak: first,
            ticks_over: Misses::default(),
            work_over: Misses::default(),
            deadlines_missed: 0,
            first_late: None,
            saves: 0,
            write: Duration::ZERO,
            worst_write: Duration::ZERO,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.ticks_ns.len()
    }

    pub(super) fn running(&self) -> bool {
        self.count() < self.config.ticks
            && (!self.config.paced || self.start.elapsed() < BUDGET * self.config.ticks as u32)
    }

    pub(super) fn record(&mut self, hs: &HostedServer, tick: Duration) {
        assert!(self.count() < self.config.ticks + 4);
        self.ticks_ns.push(tick.as_nanos().try_into().unwrap());
        self.ticks_over.note(self.ticks_ns.len(), tick);
        self.latest = sample(hs);
        for (high, now) in self.peak.iter_mut().zip(self.latest) {
            *high = (*high).max(now);
        }
    }

    pub(super) fn save_due(&self) -> bool {
        self.count().is_multiple_of(MINUTE)
            || (self.config.ticks <= MINUTE && self.count() == self.config.ticks / 2)
    }

    pub(super) fn save_count(&self) -> usize {
        self.saves
    }

    pub(super) fn saved(
        &mut self,
        write: Duration,
        dat: u64,
        total: u64,
        reopened: bool,
        check: Duration,
    ) {
        self.saves += 1;
        self.write += write;
        self.worst_write = self.worst_write.max(write);
        eprintln!(
            "hosted_soak save={} tick={} write_ms={:.3} world_dat_B={dat} folder_B={total} verified_chunks={reopened} check_ms={:.3} process_peak_RSS_KiB={} tick_overruns={} first_tick={:?} gauges_now={:?} peaks={:?}",
            self.saves,
            self.count(),
            ms(write),
            ms(check),
            peak_rss(),
            self.ticks_over.count,
            self.ticks_over.first,
            self.latest,
            self.peak
        );
    }

    pub(super) fn pace(&mut self) {
        let now = Instant::now();
        let n = self.count();
        self.work_over.note(n, now.duration_since(self.cycle));
        if self.config.paced {
            // Use an absolute schedule. A late tick never earns a fresh 50 ms
            // and a sustained overload cannot extend the test indefinitely.
            let due = self.start + BUDGET * n as u32;
            if now > due {
                self.deadlines_missed += 1;
                self.first_late.get_or_insert(n);
            } else {
                std::thread::sleep(due.duration_since(now));
            }
        }
        self.cycle = Instant::now();
    }

    pub(super) fn report(&mut self) {
        let seconds = self.start.elapsed().as_secs_f64();
        let n = self.count();
        assert!(n > 0);
        self.ticks_ns.sort_unstable();
        let pct = |p| percentile(&self.ticks_ns, p) as f64 / 1e6;
        eprintln!(
            "hosted_soak ticks={n}/{} wall_s={seconds:.3} ticks_per_s={:.3} tick_ms p50={:.3} p95={:.3} p99={:.3} max={:.3}",
            self.config.ticks,
            n as f64 / seconds,
            pct(50),
            pct(95),
            pct(99),
            pct(100)
        );
        eprintln!(
            "hosted_soak tick_over_50ms={} first={:?} work_over_50ms={} first={:?} paced={} deadlines_missed={} first_late={:?}",
            self.ticks_over.count,
            self.ticks_over.first,
            self.work_over.count,
            self.work_over.first,
            self.config.paced,
            self.deadlines_missed,
            self.first_late
        );
        eprintln!(
            "hosted_soak periodic_saves={} write_total_ms={:.3} write_max_ms={:.3} process_peak_RSS_KiB={}",
            self.saves,
            ms(self.write),
            ms(self.worst_write),
            peak_rss()
        );
        let end = self.latest;
        for (i, gauge) in GAUGES.iter().enumerate() {
            eprintln!(
                "hosted_soak {gauge} start={} peak={} end={} growth={:+}",
                self.first[i],
                self.peak[i],
                end[i],
                end[i] as i64 - self.first[i] as i64
            );
        }
    }
}

fn ms(span: Duration) -> f64 {
    span.as_secs_f64() * 1000.0
}

fn percentile(sorted: &[u64], p: usize) -> u64 {
    sorted[(sorted.len() * p).div_ceil(100) - 1]
}

pub(super) fn dir_bytes(folder: &Path) -> u64 {
    let mut total = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_file() {
            total += entry.metadata().unwrap().len();
        } else if kind.is_dir() {
            total += dir_bytes(&entry.path());
        }
    }
    total
}

pub(super) fn peak_rss() -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        })
        .map_or_else(|| "unavailable".into(), |n| n.to_string())
}

#[test]
fn duration_is_opt_in_and_bounded() {
    assert!(!Config::parse(None).unwrap().paced);
    assert_eq!(Config::parse(Some("15")).unwrap().ticks, 300);
    assert_eq!(Config::parse(Some("28800")).unwrap().ticks, MAX_TICKS);
    for bad in ["", "0", "14", "28801", "18446744073709551615", "1.5"] {
        assert!(Config::parse(Some(bad)).is_none());
    }
}

#[test]
fn nearest_rank_preserves_first_stall_and_counts_strict_overruns() {
    let mut sorted = vec![1; 98];
    sorted.extend([55, 86]);
    assert_eq!(percentile(&sorted, 95), 1);
    assert_eq!(percentile(&sorted, 99), 55);
    assert_eq!(percentile(&sorted, 100), 86);
    let mut misses = Misses::default();
    for (i, ms) in [50, 55, 86].into_iter().enumerate() {
        misses.note(i + 1, Duration::from_millis(ms));
    }
    assert_eq!(misses.count, 2);
    assert_eq!(misses.first, Some((2, Duration::from_millis(55))));
}
