//! Where one hosted tick's time went, for the offline hosted load
//! (`docs/testing/hosted-soak.md`). Test builds only, and only on a thread
//! that armed it: a lap adds the time since the previous lap to its name, so
//! the laps of a tick add up to the tick. Counts travel the same way.
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub(crate) struct Laps {
    pub(crate) spent: Vec<(&'static str, Duration)>,
    pub(crate) counts: Vec<(&'static str, u64)>,
}

struct Active {
    last: Instant,
    laps: Laps,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

fn add<T: std::ops::AddAssign>(rows: &mut Vec<(&'static str, T)>, name: &'static str, by: T) {
    match rows.iter_mut().find(|(n, _)| *n == name) {
        Some((_, total)) => *total += by,
        None => rows.push((name, by)),
    }
}

/// The work since the previous lap (or since [`timed`] began) was `name`.
pub(crate) fn lap(name: &'static str) {
    ACTIVE.with(|slot| {
        if let Some(active) = slot.borrow_mut().as_mut() {
            let now = Instant::now();
            add(&mut active.laps.spent, name, now - active.last);
            active.last = now;
        }
    });
}

/// Count `by` units of `name` in this tick.
pub(crate) fn count(name: &'static str, by: u64) {
    ACTIVE.with(|slot| {
        if let Some(active) = slot.borrow_mut().as_mut() {
            add(&mut active.laps.counts, name, by);
        }
    });
}

/// Run `tick` with laps on. Time after its last lap is `rest`.
pub(crate) fn timed<T>(tick: impl FnOnce() -> T) -> (T, Laps) {
    ACTIVE.with(|slot| {
        *slot.borrow_mut() = Some(Active { last: Instant::now(), laps: Laps::default() });
    });
    let out = tick();
    lap("rest");
    let laps = ACTIVE.with(|slot| slot.borrow_mut().take()).map(|a| a.laps).unwrap_or_default();
    (out, laps)
}
